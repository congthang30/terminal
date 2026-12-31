use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};

use crate::context::entry::{EntryRef, Lifecycle, StoredEntryMetadata};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{EntryId, ThreadId};
use crate::context::policy::Actor;
use crate::context::search_fts::{delete_entry_fts_tx, invalidate_summary_cache_tx};
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};
use crate::context::store_grants::verify_actor_scope;

pub const DEFAULT_NOTICE_RETENTION_COUNT: i64 = 10_000;
pub const DEFAULT_RECEIPT_RETENTION_MS: i64 = 7 * 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeNotice {
    pub workspace_revision: i64,
    pub ordinal: i64,
    pub thread_id: Option<ThreadId>,
    pub entity_id: String,
    pub kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryVersionSummary {
    pub entry_ref: EntryRef,
    pub lifecycle: Lifecycle,
    pub created_revision: i64,
    pub changed_revision: i64,
    pub author: String,
}

impl ContextStore {
    pub fn delete_entry(
        &mut self,
        actor: &Actor,
        thread_id: &ThreadId,
        entry_id: &EntryId,
    ) -> Result<i64, ContextError> {
        if !actor.is_human() {
            return Err(ContextError::denied("only user actions may delete entries"));
        }
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let _ = verify_actor_scope(&tx, actor, thread_id, now_ms, false)?;
        let lifecycle_raw: String = tx
            .query_row(
                "SELECT lifecycle FROM entry WHERE thread_id=?1 AND id=?2",
                rusqlite::params![thread_id.as_str(), entry_id.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| ContextError::not_found("entry not found"))?;
        let lc = Lifecycle::parse_str(&lifecycle_raw)?;
        if lc == Lifecycle::Deleted {
            return Err(ContextError::gone("entry already deleted"));
        }
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE entry
             SET lifecycle='deleted', body=NULL, metadata=NULL, source_turn=NULL,
                 changed_revision=?1, deleted_revision=?1
             WHERE thread_id=?2 AND id=?3",
            rusqlite::params![rev, thread_id.as_str(), entry_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE thread SET last_changed_revision=?1 WHERE id=?2",
            rusqlite::params![rev, thread_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        delete_entry_fts_tx(&tx, entry_id.as_str())?;
        invalidate_summary_cache_tx(&tx, thread_id.as_str())?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(thread_id.as_str()),
            entry_id.as_str(),
            "entry_deleted",
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(rev)
    }

    pub fn list_series_history(
        &self,
        actor: &Actor,
        thread_id: &ThreadId,
        entry_id: &EntryId,
    ) -> Result<Vec<EntryVersionSummary>, ContextError> {
        let now_ms = self.now_ms();
        let (_ws, grant) = verify_actor_scope(&self.conn, actor, thread_id, now_ms, false)?;
        if let Some(ref g) = grant
            && (!g.scope.can_read_list || g.scope.single_doc_ref.is_some())
        {
            return Err(ContextError::denied("grant lacks history read capability"));
        }
        let (series, target_meta): (String, Option<String>) = self
            .conn
            .query_row(
                "SELECT series, metadata FROM entry WHERE thread_id=?1 AND id=?2",
                rusqlite::params![thread_id.as_str(), entry_id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(|_| ContextError::not_found("entry not found"))?;
        if !actor.is_human() {
            match target_meta {
                Some(ref json) => {
                    let meta: StoredEntryMetadata = serde_json::from_str(json)
                        .map_err(|_| ContextError::incompatible("corrupt metadata"))?;
                    if !crate::context::policy::is_visible_to_actor(
                        meta.audience_principals.as_deref(),
                        actor,
                    ) {
                        return Err(ContextError::not_found("entry not found"));
                    }
                }
                None => return Err(ContextError::not_found("entry not found")),
            }
        }
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,version,lifecycle,created_revision,changed_revision,author,metadata
                 FROM entry WHERE thread_id=?1 AND series=?2 ORDER BY version ASC",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![thread_id.as_str(), series], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i32>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<String>>(6)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in rows {
            let row = item.map_err(map_sqlite_error)?;
            if !actor.is_human() {
                let Some(ref json) = row.6 else {
                    continue;
                };
                let meta: StoredEntryMetadata = serde_json::from_str(json)
                    .map_err(|_| ContextError::incompatible("corrupt metadata"))?;
                if !crate::context::policy::is_visible_to_actor(
                    meta.audience_principals.as_deref(),
                    actor,
                ) {
                    continue;
                }
            }
            out.push(EntryVersionSummary {
                entry_ref: EntryRef {
                    id: EntryId::parse(row.0)?,
                    version: row.1,
                },
                lifecycle: Lifecycle::parse_str(&row.2)?,
                created_revision: row.3,
                changed_revision: row.4,
                author: row.5,
            });
        }
        Ok(out)
    }

    pub fn poll_notices(
        &self,
        after_revision: i64,
        after_ordinal: i64,
        limit: usize,
    ) -> Result<Vec<ChangeNotice>, ContextError> {
        let cap = i64::try_from(limit.clamp(1, 500)).unwrap_or(500);
        let mut stmt = self
            .conn
            .prepare(
                "SELECT workspace_revision, ordinal, thread_id, entity_id, kind
                 FROM change_notice
                 WHERE workspace_revision > ?1
                    OR (workspace_revision = ?1 AND ordinal > ?2)
                 ORDER BY workspace_revision ASC, ordinal ASC
                 LIMIT ?3",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![after_revision, after_ordinal, cap], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in rows {
            let row = item.map_err(map_sqlite_error)?;
            let tid = match row.2 {
                Some(raw) => Some(ThreadId::parse(raw)?),
                None => None,
            };
            out.push(ChangeNotice {
                workspace_revision: row.0,
                ordinal: row.1,
                thread_id: tid,
                entity_id: row.3,
                kind: row.4,
            });
        }
        Ok(out)
    }

    pub fn prune_retention(
        &mut self,
        keep_notices: i64,
        receipt_max_age_ms: i64,
    ) -> Result<(usize, usize), ContextError> {
        let now_ms = self.now_ms();
        let cutoff_ms = now_ms.saturating_sub(receipt_max_age_ms.max(DEFAULT_RECEIPT_RETENTION_MS));
        let keep = keep_notices.max(100);
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let pruned_notices = tx
            .execute(
                "DELETE FROM change_notice
                 WHERE rowid NOT IN (
                   SELECT rowid FROM change_notice
                   ORDER BY workspace_revision DESC, ordinal DESC
                   LIMIT ?1
                 )",
                rusqlite::params![keep],
            )
            .map_err(map_sqlite_error)?;
        let pruned_receipts = tx
            .execute(
                "DELETE FROM receipt WHERE created_ms < ?1",
                rusqlite::params![cutoff_ms],
            )
            .map_err(map_sqlite_error)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok((pruned_notices, pruned_receipts))
    }
}
