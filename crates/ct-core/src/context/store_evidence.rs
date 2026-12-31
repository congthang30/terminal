use rusqlite::TransactionBehavior;

use crate::context::claim::{
    ADVISORY_CLAIM_DISCLAIMER, ClaimConflictWarning, FileClaim, normalize_claim_path_key,
};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{ThreadId, generate_opaque_id};
use crate::context::snapshot::EvidenceSnapshot;
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};

#[derive(Debug, Clone)]
pub struct AcquireClaimInput {
    pub thread_id: ThreadId,
    pub worktree_key: String,
    pub rel_path: String,
    pub owner_principal: String,
    pub task_id: Option<String>,
    pub ttl_ms: i64,
}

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

    pub fn acquire_file_claim(
        &mut self,
        input: AcquireClaimInput,
    ) -> Result<Result<FileClaim, ClaimConflictWarning>, ContextError> {
        if input.ttl_ms <= 0 {
            return Err(ContextError::invalid("claim ttl must be positive"));
        }
        let (path_key, display_path) = normalize_claim_path_key(&input.rel_path)?;
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;

        // Expire any stale leases before checking conflict.
        tx.execute(
            "UPDATE file_claim SET revoked_ms=?1
             WHERE worktree_key=?2 AND path_key=?3 AND revoked_ms IS NULL AND expires_ms<=?1",
            rusqlite::params![now_ms, input.worktree_key, path_key],
        )
        .map_err(map_sqlite_error)?;

        let existing: Option<(String, String)> = match tx.query_row(
            "SELECT id, owner_principal FROM file_claim
             WHERE worktree_key=?1 AND path_key=?2 AND revoked_ms IS NULL AND expires_ms>?3",
            rusqlite::params![input.worktree_key, path_key, now_ms],
            |r| Ok((r.get(0)?, r.get(1)?)),
        ) {
            Ok(v) => Some(v),
            Err(rusqlite::Error::QueryReturnedNoRows) => None,
            Err(err) => return Err(map_sqlite_error(err)),
        };
        if let Some((conflict_id, owner)) = existing
            && owner != input.owner_principal
        {
            tx.commit().map_err(map_sqlite_error)?;
            return Ok(Err(ClaimConflictWarning {
                requested_path: display_path,
                conflicting_claim_id: conflict_id,
                conflicting_owner: owner,
                worktree_key: input.worktree_key,
                advisory_note: ADVISORY_CLAIM_DISCLAIMER.into(),
            }));
        }

        // Revoke previous active lease by same owner only when renewing.
        tx.execute(
            "UPDATE file_claim SET revoked_ms=?1
             WHERE worktree_key=?2 AND path_key=?3 AND owner_principal=?4 AND revoked_ms IS NULL",
            rusqlite::params![now_ms, input.worktree_key, path_key, input.owner_principal],
        )
        .map_err(map_sqlite_error)?;

        let next_epoch: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(fencing_epoch), 0) + 1 FROM file_claim
                 WHERE worktree_key=?1 AND path_key=?2",
                rusqlite::params![input.worktree_key, path_key],
                |r| r.get(0),
            )
            .map_err(map_sqlite_error)?;
        let claim_id = generate_opaque_id("clm", 10)?;
        let rev = allocate_revision_tx(&tx)?;
        let expires_ms = now_ms.saturating_add(input.ttl_ms);

        tx.execute(
            "INSERT INTO file_claim(
               id,thread_id,worktree_key,path_key,display_path,owner_principal,
               task_id,fencing_epoch,expires_ms,revoked_ms,created_revision
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,NULL,?10)",
            rusqlite::params![
                claim_id,
                input.thread_id.as_str(),
                input.worktree_key,
                path_key,
                display_path,
                input.owner_principal,
                input.task_id,
                next_epoch,
                expires_ms,
                rev,
            ],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(input.thread_id.as_str()),
            &claim_id,
            "file_claim_acquired",
        )?;
        tx.commit().map_err(map_sqlite_error)?;

        Ok(Ok(FileClaim {
            id: claim_id,
            thread_id: input.thread_id,
            worktree_key: input.worktree_key,
            path_key,
            display_path,
            owner_principal: input.owner_principal,
            task_id: input.task_id,
            fencing_epoch: next_epoch,
            expires_ms,
            revoked_ms: None,
            advisory_note: ADVISORY_CLAIM_DISCLAIMER.into(),
        }))
    }

    pub fn release_file_claim(&mut self, claim_id: &str) -> Result<bool, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let updated = tx
            .execute(
                "UPDATE file_claim SET revoked_ms=?1 WHERE id=?2 AND revoked_ms IS NULL",
                rusqlite::params![now_ms, claim_id],
            )
            .map_err(map_sqlite_error)?;
        if updated > 0 {
            let rev = allocate_revision_tx(&tx)?;
            emit_notice_tx(&tx, rev, 0, None, claim_id, "file_claim_released")?;
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(updated > 0)
    }

    pub fn list_active_claims(&self, worktree_key: &str) -> Result<Vec<FileClaim>, ContextError> {
        let now_ms = self.now_ms();
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,thread_id,worktree_key,path_key,display_path,owner_principal,
                        task_id,fencing_epoch,expires_ms,revoked_ms
                 FROM file_claim
                 WHERE worktree_key=?1 AND revoked_ms IS NULL AND expires_ms>?2
                 ORDER BY path_key ASC",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![worktree_key, now_ms], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, Option<i64>>(9)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in rows {
            let row = item.map_err(map_sqlite_error)?;
            out.push(FileClaim {
                id: row.0,
                thread_id: ThreadId::parse(row.1)?,
                worktree_key: row.2,
                path_key: row.3,
                display_path: row.4,
                owner_principal: row.5,
                task_id: row.6,
                fencing_epoch: row.7,
                expires_ms: row.8,
                revoked_ms: row.9,
                advisory_note: ADVISORY_CLAIM_DISCLAIMER.into(),
            });
        }
        Ok(out)
    }
}
