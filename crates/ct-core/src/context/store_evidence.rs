use rusqlite::TransactionBehavior;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::ThreadId;
use crate::context::snapshot::EvidenceSnapshot;
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};

pub use crate::context::store_claims::AcquireClaimInput;

impl ContextStore {
    pub fn record_snapshot(
        &mut self,
        thread_id: &ThreadId,
        snapshot: &EvidenceSnapshot,
    ) -> Result<i64, ContextError> {
        let payload_json = serde_json::to_string(snapshot)
            .map_err(|_| ContextError::invalid("snapshot encode failed"))?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "INSERT INTO evidence_snapshot(
               id,thread_id,worktree_key,branch,base_commit,fingerprint_sha256,
               is_incomplete,is_unstable,payload_json,created_ms,created_revision
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            rusqlite::params![
                snapshot.snapshot_id,
                thread_id.as_str(),
                snapshot.repo.worktree_root,
                snapshot.repo.branch,
                snapshot.repo.base_commit,
                snapshot.fingerprint_sha256,
                i32::from(snapshot.is_incomplete),
                i32::from(snapshot.is_unstable),
                payload_json,
                snapshot.captured_ms,
                rev,
            ],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE thread SET last_changed_revision=?1 WHERE id=?2",
            rusqlite::params![rev, thread_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(thread_id.as_str()),
            &snapshot.snapshot_id,
            "evidence_snapshot",
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(rev)
    }

    pub fn get_snapshot(
        &self,
        snapshot_id: &str,
    ) -> Result<Option<EvidenceSnapshot>, ContextError> {
        let mut stmt = self
            .conn
            .prepare("SELECT payload_json FROM evidence_snapshot WHERE id=?1")
            .map_err(map_sqlite_error)?;
        let mut rows = stmt
            .query(rusqlite::params![snapshot_id])
            .map_err(map_sqlite_error)?;
        let Some(row) = rows.next().map_err(map_sqlite_error)? else {
            return Ok(None);
        };
        let raw: String = row.get(0).map_err(map_sqlite_error)?;
        let snap = serde_json::from_str(&raw)
            .map_err(|_| ContextError::incompatible("corrupt snapshot json"))?;
        Ok(Some(snap))
    }

    pub fn list_snapshots(
        &self,
        thread_id: &ThreadId,
    ) -> Result<Vec<EvidenceSnapshot>, ContextError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT payload_json FROM evidence_snapshot
                 WHERE thread_id=?1 ORDER BY created_revision DESC",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![thread_id.as_str()], |r| {
                r.get::<_, String>(0)
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in rows {
            let raw = item.map_err(map_sqlite_error)?;
            let snap: EvidenceSnapshot = serde_json::from_str(&raw)
                .map_err(|_| ContextError::incompatible("corrupt snapshot json"))?;
            out.push(snap);
        }
        Ok(out)
    }
}
