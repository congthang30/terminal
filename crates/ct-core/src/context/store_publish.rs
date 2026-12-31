use rusqlite::{Transaction, TransactionBehavior};

use crate::context::digest::{CanonicalDigestInput, OperationIdentity, compute_canonical_digest};
use crate::context::entry::{
    EntryDetails, EntryKind, EntryRef, PublishReceipt, StoredEntryMetadata, VerificationStatus,
};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{EntryId, SeriesId, ThreadId};
use crate::context::policy::{Actor, ActorKind, GrantBinding};
use crate::context::search_fts::{
    delete_entry_fts_tx, invalidate_summary_cache_tx, upsert_entry_fts_tx,
};
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};
use crate::context::store_grants::verify_actor_scope;
use crate::context::store_publish_validate::{
    SupersedeTarget, ValidatedPublish, check_recent_duplicate_tx, check_write_permission,
    lookup_receipt_tx, resolve_verification, validate_parents_tx, validate_publish_input,
    validate_supersede_tx,
};

#[derive(Debug, Clone)]
pub struct PublishInput {
    pub thread_id: ThreadId,
    pub kind: EntryKind,
    pub body: String,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub task_id: Option<String>,
    pub parents: Vec<EntryRef>,
    pub supersedes: Option<EntryRef>,
    pub details: Option<EntryDetails>,
    pub source_turn: Option<String>,
    pub audience_principals: Option<Vec<String>>,
    pub verification_status: Option<VerificationStatus>,
    pub allow_duplicate_intent: bool,
}

impl ContextStore {
    pub fn publish(
        &mut self,
        actor: &Actor,
        op: &OperationIdentity,
        input: PublishInput,
    ) -> Result<PublishReceipt, ContextError> {
        let valid = validate_publish_input(&input)?;
        let verification = resolve_verification(actor, input.verification_status)?;
        let extra_bytes = u64::try_from(valid.body.len() + 2048).unwrap_or(4096);
        self.check_quota_for_write(extra_bytes)?;

        let now_ms = self.now_ms();
        let workspace_id = self.config.workspace_id.clone();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;

        let (_ws, grant) = verify_actor_scope(&tx, actor, &input.thread_id, now_ms, true)?;
        check_write_permission(actor, grant.as_ref(), input.kind)?;

        let conv_key = match &actor.kind {
            ActorKind::BoundAgent {
                conversation_key, ..
            } => conversation_key.as_ref(),
            ActorKind::HumanUi { .. } => None,
        };
        let digest = compute_canonical_digest(&CanonicalDigestInput {
            workspace_id: &workspace_id,
            thread_id: &input.thread_id,
            principal: actor.principal(),
            conversation_key: conv_key,
            task_id: valid.task_id.as_deref(),
            kind: input.kind,
            parents: &valid.parents,
            supersedes: valid.supersedes.as_ref(),
            body: &valid.body,
            title: valid.title.as_deref(),
            summary: valid.summary.as_deref(),
            tags: &valid.tags,
            details: valid.details.as_ref(),
        })?;

        if let Some(replayed) = lookup_receipt_tx(&tx, &input.thread_id, actor, op, &digest)? {
            tx.commit().map_err(map_sqlite_error)?;
            return Ok(replayed);
        }
        if !input.allow_duplicate_intent {
            check_recent_duplicate_tx(&tx, &input.thread_id, actor.principal(), &digest, now_ms)?;
        }

        if let Some(ref tid_str) = valid.task_id {
            let exists: i64 = tx
                .query_row(
                    "SELECT COUNT(1) FROM agent_task WHERE thread_id=?1 AND id=?2",
                    rusqlite::params![input.thread_id.as_str(), tid_str],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_error)?;
            if exists == 0 {
                return Err(ContextError::not_found("referenced task_id not found"));
            }
        }
        validate_parents_tx(&tx, &input.thread_id, &valid.parents, actor)?;
        let supersede = match &valid.supersedes {
            Some(target) => Some(validate_supersede_tx(
                &tx,
                &input.thread_id,
                target,
                grant.as_ref(),
                actor,
            )?),
            None => None,
        };

        let receipt = commit_publish_tx(
            &tx,
            actor,
            grant.as_ref(),
            op,
            &digest,
            &input,
            valid,
            supersede,
            verification,
            now_ms,
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(receipt)
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "atomic publish commit writes entry, supersede, links, receipt, and notices"
)]
fn commit_publish_tx(
    tx: &Transaction<'_>,
    actor: &Actor,
    grant: Option<&GrantBinding>,
    op: &OperationIdentity,
    digest: &str,
    input: &PublishInput,
    valid: ValidatedPublish,
    supersede: Option<SupersedeTarget>,
    verification: VerificationStatus,
    now_ms: i64,
) -> Result<PublishReceipt, ContextError> {
    let rev = allocate_revision_tx(tx)?;
    let mut ordinal: i64 = 0;

    let (series, version, audience) = if let Some(ref sup) = supersede {
        let updated = tx
            .execute(
                "UPDATE entry SET lifecycle='superseded', changed_revision=?1
                 WHERE thread_id=?2 AND id=?3 AND series=?4 AND lifecycle='effective'",
                rusqlite::params![
                    rev,
                    input.thread_id.as_str(),
                    sup.entry_id.as_str(),
                    sup.series.as_str()
                ],
            )
            .map_err(map_sqlite_error)?;
        if updated != 1 {
            return Err(ContextError::stale_version("concurrent supersede detected"));
        }
        delete_entry_fts_tx(tx, sup.entry_id.as_str())?;
        emit_notice_tx(
            tx,
            rev,
            ordinal,
            Some(input.thread_id.as_str()),
            sup.entry_id.as_str(),
            "entry_superseded",
        )?;
        ordinal += 1;
        (
            sup.series.clone(),
            sup.next_version,
            sup.inherited_audience.clone(),
        )
    } else {
        (SeriesId::generate()?, 1, input.audience_principals.clone())
    };

    let entry_id = EntryId::generate()?;
    let meta = StoredEntryMetadata {
        title: valid.title,
        summary: valid.summary,
        tags: valid.tags,
        task_id: valid.task_id,
        provider: actor.provider().cloned(),
        details: valid.details,
        estimated_tokens: valid.estimated_tokens,
        audience_principals: audience,
        owner_principal: actor.principal().to_string(),
        related_files: valid.related_files,
        series: series.clone(),
    };
    let meta_json = serde_json::to_string(&meta)
        .map_err(|_| ContextError::invalid("metadata encode failed"))?;
    let binding_id = grant.map(|g| g.id.as_str());

    tx.execute(
        "INSERT INTO entry(
           id,thread_id,binding_id,author,source,source_turn,series,version,kind,
           body,metadata,created_ms,created_revision,changed_revision,deleted_revision,
           lifecycle,freshness,verification_status
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?13,NULL,'effective','valid',?14)",
        rusqlite::params![
            entry_id.as_str(),
            input.thread_id.as_str(),
            binding_id,
            actor.author_label(),
            actor.source().as_str(),
            input.source_turn.as_deref(),
            series.as_str(),
            version,
            input.kind.as_str(),
            valid.body,
            meta_json,
            now_ms,
            rev,
            verification.as_str(),
        ],
    )
    .map_err(map_sqlite_error)?;

    for parent in &valid.parents {
        tx.execute(
            "INSERT INTO link(thread_id,child,parent,relation) VALUES(?1,?2,?3,'depends')",
            rusqlite::params![
                input.thread_id.as_str(),
                entry_id.as_str(),
                parent.id.as_str()
            ],
        )
        .map_err(map_sqlite_error)?;
    }
    if let Some(ref sup) = supersede {
        tx.execute(
            "INSERT INTO link(thread_id,child,parent,relation) VALUES(?1,?2,?3,'supersedes')",
            rusqlite::params![
                input.thread_id.as_str(),
                entry_id.as_str(),
                sup.entry_id.as_str()
            ],
        )
        .map_err(map_sqlite_error)?;
    }

    tx.execute(
        "INSERT INTO receipt(thread_id,principal,namespace,operation_key,digest,entry_id,committed_revision,created_ms)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        rusqlite::params![
            input.thread_id.as_str(),
            actor.principal(),
            op.namespace.as_str(),
            op.key.as_str(),
            digest,
            entry_id.as_str(),
            rev,
            now_ms,
        ],
    )
    .map_err(map_sqlite_error)?;

    tx.execute(
        "UPDATE thread SET last_changed_revision=?1 WHERE id=?2",
        rusqlite::params![rev, input.thread_id.as_str()],
    )
    .map_err(map_sqlite_error)?;
    upsert_entry_fts_tx(
        tx,
        input.thread_id.as_str(),
        entry_id.as_str(),
        &meta,
        &valid.body,
    )?;
    invalidate_summary_cache_tx(tx, input.thread_id.as_str())?;
    emit_notice_tx(
        tx,
        rev,
        ordinal,
        Some(input.thread_id.as_str()),
        entry_id.as_str(),
        "entry_published",
    )?;

    Ok(PublishReceipt {
        entry_ref: EntryRef {
            id: entry_id,
            version,
        },
        committed_revision: rev,
        replayed: false,
    })
}
