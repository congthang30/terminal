use rusqlite::TransactionBehavior;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::handoff::{AgentTask, DEFAULT_TASK_LEASE_MS, TaskStatus};
use crate::context::identity::generate_opaque_id;
use crate::context::policy::Actor;
use crate::context::search_fts::invalidate_summary_cache_tx;
use crate::context::store::{
    ContextStore, allocate_revision_tx, emit_notice_tx, read_workspace_state,
};
use crate::context::store_grants::verify_actor_thread_scope_tx;
use crate::context::store_grants_row::parse_grant_row;

const MIN_LEASE_MS: i64 = 1_000;
const MAX_LEASE_MS: i64 = 3_600_000;
use crate::context::store_handoff_row::{load_task_by_id, record_task_event_tx};

impl ContextStore {
    pub fn dispatch_task(
        &mut self,
        actor: &Actor,
        task_id: &str,
        expected_revision: i64,
    ) -> Result<AgentTask, ContextError> {
        if !actor.is_human() {
            return Err(ContextError::denied("only user may dispatch task offers"));
        }
        self.transition_task_simple(
            actor,
            task_id,
            expected_revision,
            TaskStatus::Draft,
            TaskStatus::Pending,
            None,
        )
    }

    /// Re-verifies inside one atomic SQLite `IMMEDIATE` transaction that an active, writable,
    /// non-single-doc grant exists for the task's `target_principal` on `task.thread_id` before
    /// transitioning `Draft -> Pending` (zero TOCTOU window).
    pub fn dispatch_task_verified(
        &mut self,
        actor: &Actor,
        task_id: &str,
        expected_revision: i64,
    ) -> Result<AgentTask, ContextError> {
        if !actor.is_human() {
            return Err(ContextError::denied("only user may dispatch task offers"));
        }
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let ws = read_workspace_state(&tx)?;
        if !ws.enabled {
            return Err(ContextError::denied("workspace shared context disabled"));
        }
        let task = load_task_by_id(&tx, task_id)?;
        if task.status != TaskStatus::Draft || task.revision != expected_revision {
            return Err(ContextError::conflict("task state or revision mismatch"));
        }
        let mut stmt = tx
            .prepare(
                "SELECT id,thread_id,principal,instance_id,connection_id,conversation_key,
                        binding_epoch,policy_epoch,scope_json,expires_ms,revoked_ms
                 FROM grant_binding
                 WHERE thread_id=?1 AND principal=?2 AND revoked_ms IS NULL
                   AND expires_ms>?3 AND policy_epoch=?4",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(
                rusqlite::params![
                    task.thread_id.as_str(),
                    task.target_principal,
                    now_ms,
                    ws.policy_epoch
                ],
                parse_grant_row,
            )
            .map_err(map_sqlite_error)?;
        let mut has_writable_target = false;
        for row in rows {
            let g = row.map_err(map_sqlite_error)??;
            if g.scope.single_doc_ref.is_none() && !g.scope.allowed_write_kinds.is_empty() {
                has_writable_target = true;
                break;
            }
        }
        drop(stmt);
        if !has_writable_target {
            return Err(ContextError::denied(
                "target agent lacks an active writable grant on this thread",
            ));
        }
        let rev = allocate_revision_tx(&tx)?;
        let updated = tx
            .execute(
                "UPDATE agent_task SET status='pending', revision=revision+1, updated_revision=?1
                 WHERE id=?2 AND status='draft' AND revision=?3",
                rusqlite::params![rev, task_id, expected_revision],
            )
            .map_err(map_sqlite_error)?;
        if updated != 1 {
            return Err(ContextError::conflict("concurrent task dispatch conflict"));
        }
        record_task_event_tx(
            &tx,
            task_id,
            actor.principal(),
            Some(TaskStatus::Draft),
            TaskStatus::Pending,
            task.active_fencing_token,
            None,
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            "task_pending",
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }

    pub fn accept_task(
        &mut self,
        actor: &Actor,
        task_id: &str,
        expected_revision: i64,
        lease_ms: Option<i64>,
    ) -> Result<AgentTask, ContextError> {
        let lease_ttl = lease_ms.unwrap_or(DEFAULT_TASK_LEASE_MS);
        if !(MIN_LEASE_MS..=MAX_LEASE_MS).contains(&lease_ttl) {
            return Err(ContextError::invalid(
                "lease ttl must be between 1000 and 3600000 ms",
            ));
        }
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let task = load_task_by_id(&tx, task_id)?;
        verify_actor_thread_scope_tx(&tx, actor, &task.thread_id, now_ms, true)?;
        if !actor.is_human() && task.target_principal != actor.principal() {
            return Err(ContextError::denied("actor is not target of this task"));
        }
        if task.expires_ms <= now_ms {
            return Err(ContextError::stale_version("task offer expired"));
        }
        if task.status != TaskStatus::Pending || task.revision != expected_revision {
            return Err(ContextError::conflict("task revision or status mismatch"));
        }
        let next_token = task.active_fencing_token + 1;
        let lease_until = now_ms.saturating_add(lease_ttl);
        let attempt_id = generate_opaque_id("att", 10)?;
        let rev = allocate_revision_tx(&tx)?;

        let updated = tx
            .execute(
                "UPDATE agent_task
                 SET status='accepted', revision=revision+1, active_fencing_token=?1,
                     lease_expires_ms=?2, updated_revision=?3
                 WHERE id=?4 AND status='pending' AND revision=?5",
                rusqlite::params![next_token, lease_until, rev, task_id, expected_revision],
            )
            .map_err(map_sqlite_error)?;
        if updated != 1 {
            return Err(ContextError::conflict("concurrent task accept lost CAS"));
        }
        tx.execute(
            "INSERT INTO task_attempt(id,task_id,owner_principal,fencing_token,is_active,lease_expires_ms,created_ms)
             VALUES(?1,?2,?3,?4,1,?5,?6)",
            rusqlite::params![
                attempt_id,
                task_id,
                actor.principal(),
                next_token,
                lease_until,
                now_ms
            ],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            task_id,
            actor.principal(),
            Some(TaskStatus::Pending),
            TaskStatus::Accepted,
            next_token,
            None,
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            "task_accepted",
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }

    pub fn start_task_work(
        &mut self,
        actor: &Actor,
        task_id: &str,
        fencing_token: i64,
    ) -> Result<AgentTask, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let task = load_task_by_id(&tx, task_id)?;
        verify_actor_thread_scope_tx(&tx, actor, &task.thread_id, now_ms, true)?;
        validate_active_fencing(&task, actor, fencing_token, now_ms)?;
        if !task.status.can_transition_to(TaskStatus::Working) {
            return Err(ContextError::conflict("invalid transition to working"));
        }
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE agent_task SET status='working', revision=revision+1, updated_revision=?1
             WHERE id=?2 AND active_fencing_token=?3",
            rusqlite::params![rev, task_id, fencing_token],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            task_id,
            actor.principal(),
            Some(task.status),
            TaskStatus::Working,
            fencing_token,
            None,
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            "task_working",
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }
}

pub(crate) fn validate_active_fencing(
    task: &AgentTask,
    actor: &Actor,
    fencing_token: i64,
    now_ms: i64,
) -> Result<(), ContextError> {
    if !actor.is_human() && task.target_principal != actor.principal() {
        return Err(ContextError::denied("actor does not own this task"));
    }
    if task.active_fencing_token != fencing_token {
        return Err(ContextError::stale_version("fencing token mismatch"));
    }
    if task.lease_expires_ms.is_none_or(|exp| exp <= now_ms) {
        return Err(ContextError::stale_version("task lease expired"));
    }
    Ok(())
}
