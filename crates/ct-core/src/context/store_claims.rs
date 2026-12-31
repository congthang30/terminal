use rusqlite::TransactionBehavior;

use crate::context::claim::{
    ADVISORY_CLAIM_DISCLAIMER, ClaimConflictWarning, FileClaim, normalize_claim_path_key,
};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{ThreadId, generate_opaque_id};
use crate::context::policy::Actor;
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};
use crate::context::store_grants::verify_actor_thread_scope_tx;

const MIN_CLAIM_TTL_MS: i64 = 5_000;
const MAX_CLAIM_TTL_MS: i64 = 3_600_000;
const MAX_WORKTREE_KEY_LEN: usize = 128;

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
    pub fn acquire_file_claim_as(
        &mut self,
        actor: &Actor,
        input: AcquireClaimInput,
    ) -> Result<Result<FileClaim, ClaimConflictWarning>, ContextError> {
        if !actor.is_human() && input.owner_principal != actor.principal() {
            return Err(ContextError::denied(
                "actor may only acquire file claims for own principal",
            ));
        }
        self.acquire_file_claim_inner(Some(actor), input)
    }

    pub fn acquire_file_claim(
        &mut self,
        input: AcquireClaimInput,
    ) -> Result<Result<FileClaim, ClaimConflictWarning>, ContextError> {
        self.acquire_file_claim_inner(None, input)
    }

    fn acquire_file_claim_inner(
        &mut self,
        actor: Option<&Actor>,
        input: AcquireClaimInput,
    ) -> Result<Result<FileClaim, ClaimConflictWarning>, ContextError> {
        if !(MIN_CLAIM_TTL_MS..=MAX_CLAIM_TTL_MS).contains(&input.ttl_ms) {
            return Err(ContextError::invalid(
                "claim ttl must be between 5000 and 3600000 ms",
            ));
        }
        if input.worktree_key.trim().is_empty() || input.worktree_key.len() > MAX_WORKTREE_KEY_LEN {
            return Err(ContextError::invalid("invalid worktree_key"));
        }
        let (path_key, display_path) = normalize_claim_path_key(&input.rel_path)?;
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        if let Some(a) = actor {
            verify_actor_thread_scope_tx(&tx, a, &input.thread_id, now_ms, true)?;
        }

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

    pub fn release_file_claim_as(
        &mut self,
        actor: &Actor,
        thread_id: &ThreadId,
        claim_id: &str,
    ) -> Result<bool, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        verify_actor_thread_scope_tx(&tx, actor, thread_id, now_ms, true)?;
        let updated = if actor.is_human() {
            tx.execute(
                "UPDATE file_claim SET revoked_ms=?1
                 WHERE id=?2 AND thread_id=?3 AND revoked_ms IS NULL",
                rusqlite::params![now_ms, claim_id, thread_id.as_str()],
            )
            .map_err(map_sqlite_error)?
        } else {
            tx.execute(
                "UPDATE file_claim SET revoked_ms=?1
                 WHERE id=?2 AND owner_principal=?3 AND thread_id=?4 AND revoked_ms IS NULL",
                rusqlite::params![now_ms, claim_id, actor.principal(), thread_id.as_str()],
            )
            .map_err(map_sqlite_error)?
        };
        if updated > 0 {
            let rev = allocate_revision_tx(&tx)?;
            emit_notice_tx(
                &tx,
                rev,
                0,
                Some(thread_id.as_str()),
                claim_id,
                "file_claim_released",
            )?;
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(updated > 0)
    }

    pub fn list_active_claims(&self, worktree_key: &str) -> Result<Vec<FileClaim>, ContextError> {
        self.query_active_claims(
            "SELECT id,thread_id,worktree_key,path_key,display_path,owner_principal,
                    task_id,fencing_epoch,expires_ms,revoked_ms
             FROM file_claim
             WHERE worktree_key=?1 AND revoked_ms IS NULL AND expires_ms>?2
             ORDER BY path_key ASC",
            worktree_key,
        )
    }

    pub fn list_thread_active_claims(
        &self,
        thread_id: &ThreadId,
    ) -> Result<Vec<FileClaim>, ContextError> {
        self.query_active_claims(
            "SELECT id,thread_id,worktree_key,path_key,display_path,owner_principal,
                    task_id,fencing_epoch,expires_ms,revoked_ms
             FROM file_claim
             WHERE thread_id=?1 AND revoked_ms IS NULL AND expires_ms>?2
             ORDER BY path_key ASC",
            thread_id.as_str(),
        )
    }

    fn query_active_claims(&self, sql: &str, key: &str) -> Result<Vec<FileClaim>, ContextError> {
        let now_ms = self.now_ms();
        let mut stmt = self.conn.prepare(sql).map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![key, now_ms], |r| {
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
            let r = item.map_err(map_sqlite_error)?;
            out.push(FileClaim {
                id: r.0,
                thread_id: ThreadId::parse(r.1)?,
                worktree_key: r.2,
                path_key: r.3,
                display_path: r.4,
                owner_principal: r.5,
                task_id: r.6,
                fencing_epoch: r.7,
                expires_ms: r.8,
                revoked_ms: r.9,
                advisory_note: ADVISORY_CLAIM_DISCLAIMER.into(),
            });
        }
        Ok(out)
    }
}
