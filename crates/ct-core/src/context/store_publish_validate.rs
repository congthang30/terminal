use std::collections::HashSet;

use rusqlite::Transaction;

use crate::context::digest::OperationIdentity;
use crate::context::entry::{
    EntryDetails, EntryKind, EntryRef, Freshness, Lifecycle, PublishReceipt, StoredEntryMetadata,
    VerificationStatus,
};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{EntryId, SeriesId, ThreadId};
use crate::context::policy::{
    Actor, ActorKind, DUPLICATE_WINDOW_MS, GrantBinding, can_supersede_entry, is_visible_to_actor,
};
use crate::context::resolve::evaluate_entry_freshness;
use crate::context::safety::{
    MAX_PARENTS, MAX_SUMMARY_CHARS, MAX_TITLE_CHARS, estimate_tokens, extract_related_files,
    validate_body, validate_details, validate_optional_id, validate_optional_text, validate_tags,
};
use crate::context::store_publish::PublishInput;

pub(crate) struct ValidatedPublish {
    pub body: String,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub task_id: Option<String>,
    pub parents: Vec<EntryRef>,
    pub supersedes: Option<EntryRef>,
    pub details: Option<EntryDetails>,
    pub related_files: Vec<String>,
    pub estimated_tokens: i32,
}

pub(crate) struct SupersedeTarget {
    pub entry_id: EntryId,
    pub series: SeriesId,
    pub next_version: i32,
    pub inherited_audience: Option<Vec<String>>,
}

pub(crate) fn validate_publish_input(
    input: &PublishInput,
) -> Result<ValidatedPublish, ContextError> {
    let body = validate_body(&input.body)?;
    let title = validate_optional_text(input.title.as_deref(), MAX_TITLE_CHARS, "title")?;
    let summary = validate_optional_text(input.summary.as_deref(), MAX_SUMMARY_CHARS, "summary")?;
    let tags = validate_tags(&input.tags)?;
    let task_id = validate_optional_id(input.task_id.as_deref(), "task_id")?;
    let details = validate_details(input.details.as_ref())?;
    if input.parents.len() > MAX_PARENTS {
        return Err(ContextError::too_large("too many parents"));
    }
    let mut seen = HashSet::new();
    for p in &input.parents {
        if p.version < 1 || !seen.insert(p.clone()) {
            return Err(ContextError::invalid("invalid or duplicate parent ref"));
        }
    }
    if let Some(sup) = &input.supersedes
        && sup.version < 1
    {
        return Err(ContextError::invalid("invalid supersedes version"));
    }
    let related_files = extract_related_files(details.as_ref());
    let estimated_tokens = estimate_tokens(&body);
    Ok(ValidatedPublish {
        body,
        title,
        summary,
        tags,
        task_id,
        parents: input.parents.clone(),
        supersedes: input.supersedes.clone(),
        details,
        related_files,
        estimated_tokens,
    })
}

pub(crate) fn resolve_verification(
    actor: &Actor,
    requested: Option<VerificationStatus>,
) -> Result<VerificationStatus, ContextError> {
    match (&actor.kind, requested) {
        (ActorKind::HumanUi { .. }, Some(status)) => Ok(status),
        (ActorKind::HumanUi { .. }, None) => Ok(VerificationStatus::Human),
        (ActorKind::BoundAgent { .. }, None | Some(VerificationStatus::Reported)) => {
            Ok(VerificationStatus::Reported)
        }
        (ActorKind::BoundAgent { .. }, Some(_)) => Err(ContextError::denied(
            "agents cannot self-elevate verification status",
        )),
    }
}

pub(crate) fn check_write_permission(
    actor: &Actor,
    grant: Option<&GrantBinding>,
    kind: EntryKind,
) -> Result<(), ContextError> {
    if actor.is_human() {
        return Ok(());
    }
    let Some(g) = grant else {
        return Err(ContextError::unbound("missing active grant"));
    };
    if !g.scope.allows_write(kind) {
        return Err(ContextError::denied(
            "grant does not permit publishing this kind",
        ));
    }
    Ok(())
}

pub(crate) fn lookup_receipt_tx(
    tx: &Transaction<'_>,
    thread_id: &ThreadId,
    actor: &Actor,
    op: &OperationIdentity,
    digest: &str,
) -> Result<Option<PublishReceipt>, ContextError> {
    let mut stmt = tx
        .prepare(
            "SELECT r.digest, r.entry_id, r.committed_revision, e.version, e.lifecycle
             FROM receipt r
             JOIN entry e ON e.thread_id=r.thread_id AND e.id=r.entry_id
             WHERE r.thread_id=?1 AND r.principal=?2 AND r.namespace=?3 AND r.operation_key=?4",
        )
        .map_err(map_sqlite_error)?;
    let mut rows = stmt
        .query(rusqlite::params![
            thread_id.as_str(),
            actor.principal(),
            op.namespace.as_str(),
            op.key.as_str()
        ])
        .map_err(map_sqlite_error)?;
    let Some(row) = rows.next().map_err(map_sqlite_error)? else {
        return Ok(None);
    };
    let stored_digest: String = row.get(0).map_err(map_sqlite_error)?;
    let entry_id = EntryId::parse(row.get::<_, String>(1).map_err(map_sqlite_error)?)?;
    let committed_revision: i64 = row.get(2).map_err(map_sqlite_error)?;
    let version: i32 = row.get(3).map_err(map_sqlite_error)?;
    let lifecycle = Lifecycle::parse_str(&row.get::<_, String>(4).map_err(map_sqlite_error)?)?;
    if stored_digest != digest {
        return Err(ContextError::conflict(
            "operation key reused with different payload",
        ));
    }
    if lifecycle == Lifecycle::Deleted {
        return Err(ContextError::gone("receipt points to deleted entry"));
    }
    Ok(Some(PublishReceipt {
        entry_ref: EntryRef {
            id: entry_id,
            version,
        },
        committed_revision,
        replayed: true,
    }))
}

pub(crate) fn check_recent_duplicate_tx(
    tx: &Transaction<'_>,
    thread_id: &ThreadId,
    principal: &str,
    digest: &str,
    now_ms: i64,
) -> Result<(), ContextError> {
    let since_ms = now_ms.saturating_sub(DUPLICATE_WINDOW_MS);
    let exists: i64 = tx
        .query_row(
            "SELECT COUNT(1) FROM receipt
             WHERE thread_id=?1 AND principal=?2 AND digest=?3 AND created_ms>=?4",
            rusqlite::params![thread_id.as_str(), principal, digest, since_ms],
            |r| r.get(0),
        )
        .map_err(map_sqlite_error)?;
    if exists > 0 {
        return Err(ContextError::possible_duplicate(
            "matching payload already published recently",
        ));
    }
    Ok(())
}

pub(crate) fn validate_parents_tx(
    tx: &Transaction<'_>,
    thread_id: &ThreadId,
    parents: &[EntryRef],
    actor: &Actor,
) -> Result<(), ContextError> {
    for parent in parents {
        let row = tx
            .query_row(
                "SELECT version, lifecycle, kind, freshness, metadata FROM entry
                 WHERE thread_id=?1 AND id=?2",
                rusqlite::params![thread_id.as_str(), parent.id.as_str()],
                |r| {
                    Ok((
                        r.get::<_, i32>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, Option<String>>(4)?,
                    ))
                },
            )
            .map_err(|_| ContextError::not_found("parent entry not found"))?;
        let lc = Lifecycle::parse_str(&row.1)?;
        let kind = EntryKind::parse_str(&row.2)?;
        let stored_fresh = Freshness::parse_str(&row.3)?;
        let Some(meta_json) = row.4 else {
            return Err(ContextError::not_found("parent entry deleted"));
        };
        let meta: StoredEntryMetadata = serde_json::from_str(&meta_json)
            .map_err(|_| ContextError::incompatible("corrupt parent metadata"))?;
        if !is_visible_to_actor(meta.audience_principals.as_deref(), actor) {
            return Err(ContextError::not_found("parent entry not found"));
        }
        if row.0 != parent.version {
            return Err(ContextError::stale_version("parent version mismatch"));
        }
        if lc != Lifecycle::Effective {
            return Err(ContextError::stale_version("parent entry is not effective"));
        }
        let fresh = evaluate_entry_freshness(
            tx,
            thread_id.as_str(),
            parent.id.as_str(),
            kind,
            stored_fresh,
            actor,
        )?;
        if fresh == Freshness::Stale {
            return Err(ContextError::stale_version("parent entry is stale"));
        }
    }
    Ok(())
}

pub(crate) fn validate_supersede_tx(
    tx: &Transaction<'_>,
    thread_id: &ThreadId,
    target: &EntryRef,
    grant: Option<&GrantBinding>,
    actor: &Actor,
) -> Result<SupersedeTarget, ContextError> {
    let row = tx
        .query_row(
            "SELECT series, version, lifecycle, metadata FROM entry WHERE thread_id=?1 AND id=?2",
            rusqlite::params![thread_id.as_str(), target.id.as_str()],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i32>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .map_err(|_| ContextError::not_found("supersede target not found"))?;
    let series = SeriesId::parse(row.0)?;
    let lifecycle = Lifecycle::parse_str(&row.2)?;
    let Some(meta_json) = row.3 else {
        return Err(ContextError::stale_version("supersede target deleted"));
    };
    let meta: StoredEntryMetadata = serde_json::from_str(&meta_json)
        .map_err(|_| ContextError::incompatible("corrupt target metadata"))?;
    if !is_visible_to_actor(meta.audience_principals.as_deref(), actor) {
        return Err(ContextError::not_found("supersede target not found"));
    }
    if let Some(g) = grant
        && !can_supersede_entry(&meta.owner_principal, &g.scope, actor)
    {
        return Err(ContextError::denied("actor cannot supersede this entry"));
    }
    if lifecycle != Lifecycle::Effective || row.1 != target.version {
        return Err(ContextError::stale_version(
            "supersede target is not current head",
        ));
    }
    let max_ver: i32 = tx
        .query_row(
            "SELECT MAX(version) FROM entry WHERE thread_id=?1 AND series=?2",
            rusqlite::params![thread_id.as_str(), series.as_str()],
            |r| r.get(0),
        )
        .map_err(map_sqlite_error)?;
    Ok(SupersedeTarget {
        entry_id: target.id.clone(),
        series,
        next_version: max_ver.saturating_add(1),
        inherited_audience: meta.audience_principals,
    })
}
