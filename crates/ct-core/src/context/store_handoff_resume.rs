use rusqlite::TransactionBehavior;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::handoff::{AgentTask, DEFAULT_TASK_LEASE_MS, TaskStatus};
use crate::context::identity::generate_opaque_id;
use crate::context::policy::Actor;
use crate::context::safety::{check_no_secrets, sanitize_plain_text};
use crate::context::search_fts::invalidate_summary_cache_tx;
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};
use crate::context::store_grants::verify_actor_thread_scope_tx;
use crate::context::store_handoff_ops::validate_active_fencing;
use crate::context::store_handoff_row::{load_task_by_id, record_task_event_tx};

const MIN_LEASE_MS: i64 = 1_000;
const MAX_LEASE_MS: i64 = 3_600_000;
const MAX_REASON_CHARS: usize = 256;

fn sanitize_task_reason(raw: &str) -> Result<String, ContextError> {
    check_no_secrets(raw)?;
    let clean = sanitize_plain_text(raw).trim().to_string();
    if clean.is_empty() || clean.chars().count() > MAX_REASON_CHARS {
        return Err(ContextError::invalid("reason must be 1..=256 characters"));
    }
    check_no_secrets(&clean)?;
    Ok(clean)
}

impl ContextStore {
    pub fn resume_task(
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
        if task.status != TaskStatus::Blocked || task.revision != expected_revision {
            return Err(ContextError::conflict(
                "task must be blocked at matching revision to resume",
            ));
        }
        let next_token = task.active_fencing_token + 1;
        let lease_until = now_ms.saturating_add(lease_ttl);
        let attempt_id = generate_opaque_id("att", 10)?;
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE task_attempt SET is_active=0 WHERE task_id=?1 AND is_active=1",
            rusqlite::params![task_id],
        )
        .map_err(map_sqlite_error)?;
        let updated = tx
            .execute(
                "UPDATE agent_task
                 SET status='working', revision=revision+1, active_fencing_token=?1,
                     lease_expires_ms=?2, updated_revision=?3
                 WHERE id=?4 AND status='blocked' AND revision=?5",
                rusqlite::params![next_token, lease_until, rev, task_id, expected_revision],
            )
            .map_err(map_sqlite_error)?;
        if updated != 1 {
            return Err(ContextError::conflict("concurrent task resume lost CAS"));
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
            Some(TaskStatus::Blocked),
            TaskStatus::Working,
            next_token,
            Some("resumed"),
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            "task_resumed",
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }

    pub fn block_task_as(
        &mut self,
        actor: &Actor,
        task_id: &str,
        fencing_token: i64,
        reason: &str,
    ) -> Result<AgentTask, ContextError> {
        let clean_reason = sanitize_task_reason(reason)?;
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let task = load_task_by_id(&tx, task_id)?;
        verify_actor_thread_scope_tx(&tx, actor, &task.thread_id, now_ms, true)?;
        validate_active_fencing(&task, actor, fencing_token, now_ms)?;
        if !task.status.can_transition_to(TaskStatus::Blocked) {
            return Err(ContextError::conflict("cannot block task in current state"));
        }
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE task_attempt SET is_active=0 WHERE task_id=?1 AND is_active=1",
            rusqlite::params![task_id],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE agent_task
             SET status='blocked', revision=revision+1, lease_expires_ms=NULL, updated_revision=?1
             WHERE id=?2 AND active_fencing_token=?3",
            rusqlite::params![rev, task_id, fencing_token],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            task_id,
            actor.principal(),
            Some(task.status),
            TaskStatus::Blocked,
            fencing_token,
            Some(&clean_reason),
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            "task_blocked",
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }

    pub fn reject_task(
        &mut self,
        actor: &Actor,
        task_id: &str,
        expected_revision: i64,
        reason: Option<&str>,
    ) -> Result<AgentTask, ContextError> {
        let clean_reason = reason.map(sanitize_task_reason).transpose()?;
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
        if task.status != TaskStatus::Pending || task.revision != expected_revision {
            return Err(ContextError::conflict("task revision or status mismatch"));
        }
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE agent_task SET status='rejected', revision=revision+1, updated_revision=?1
             WHERE id=?2 AND status='pending' AND revision=?3",
            rusqlite::params![rev, task_id, expected_revision],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            task_id,
            actor.principal(),
            Some(TaskStatus::Pending),
            TaskStatus::Rejected,
            task.active_fencing_token,
            clean_reason.as_deref(),
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            "task_rejected",
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }

    pub fn block_task(
        &mut self,
        actor_principal: &str,
        task_id: &str,
        reason: &str,
    ) -> Result<AgentTask, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let task = load_task_by_id(&tx, task_id)?;
        if !task.status.can_transition_to(TaskStatus::Blocked) {
            return Err(ContextError::conflict("cannot block task in current state"));
        }
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE task_attempt SET is_active=0 WHERE task_id=?1 AND is_active=1",
            rusqlite::params![task_id],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE agent_task
             SET status='blocked', revision=revision+1, lease_expires_ms=NULL, updated_revision=?1
             WHERE id=?2",
            rusqlite::params![rev, task_id],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            task_id,
            actor_principal,
            Some(task.status),
            TaskStatus::Blocked,
            task.active_fencing_token,
            Some(reason),
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            "task_blocked",
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }
}
