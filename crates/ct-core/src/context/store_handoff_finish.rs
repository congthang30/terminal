use rusqlite::TransactionBehavior;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::handoff::{AgentTask, TaskStatus};
use crate::context::policy::Actor;
use crate::context::search_fts::invalidate_summary_cache_tx;
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};
use crate::context::store_grants::verify_actor_thread_scope_tx;
use crate::context::store_handoff_ops::validate_active_fencing;
use crate::context::store_handoff_row::{load_task_by_id, record_task_event_tx};

impl ContextStore {
    pub fn complete_task(
        &mut self,
        actor: &Actor,
        task_id: &str,
        fencing_token: i64,
        result_entry_id: &str,
    ) -> Result<AgentTask, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let task = load_task_by_id(&tx, task_id)?;
        verify_actor_thread_scope_tx(&tx, actor, &task.thread_id, now_ms, true)?;
        validate_active_fencing(&task, actor, fencing_token, now_ms)?;
        if !task.status.can_transition_to(TaskStatus::Completed) {
            return Err(ContextError::conflict("task must be working to complete"));
        }
        if result_entry_id.trim().is_empty() {
            return Err(ContextError::invalid("result_entry_id is required"));
        }
        let entry_exists: i64 = tx
            .query_row(
                "SELECT COUNT(1) FROM entry WHERE thread_id=?1 AND id=?2 AND lifecycle<>'deleted'",
                rusqlite::params![task.thread_id.as_str(), result_entry_id],
                |r| r.get(0),
            )
            .map_err(map_sqlite_error)?;
        if entry_exists == 0 {
            return Err(ContextError::not_found(
                "result_entry_id does not exist in thread",
            ));
        }
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE task_attempt SET is_active=0 WHERE task_id=?1 AND is_active=1",
            rusqlite::params![task_id],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE agent_task
             SET status='completed', revision=revision+1, result_entry_id=?1,
                 lease_expires_ms=NULL, updated_revision=?2
             WHERE id=?3 AND active_fencing_token=?4",
            rusqlite::params![result_entry_id, rev, task_id, fencing_token],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            task_id,
            actor.principal(),
            Some(task.status),
            TaskStatus::Completed,
            fencing_token,
            Some(result_entry_id),
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            "task_completed",
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }

    pub fn verify_task(
        &mut self,
        actor: &Actor,
        task_id: &str,
        expected_revision: i64,
        approved: bool,
        note: Option<&str>,
    ) -> Result<AgentTask, ContextError> {
        if !actor.is_human() {
            return Err(ContextError::denied("human verification required"));
        }
        let target = if approved {
            TaskStatus::Verified
        } else {
            TaskStatus::Disputed
        };
        self.transition_task_simple(
            actor,
            task_id,
            expected_revision,
            TaskStatus::Completed,
            target,
            note,
        )
    }

    pub fn request_cancel_task(
        &mut self,
        actor: &Actor,
        task_id: &str,
    ) -> Result<AgentTask, ContextError> {
        if !actor.is_human() {
            return Err(ContextError::denied("only user may request cancel"));
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE agent_task SET cancel_requested=1, updated_revision=?1 WHERE id=?2",
            rusqlite::params![rev, task_id],
        )
        .map_err(map_sqlite_error)?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }

    pub fn confirm_cancel_task(
        &mut self,
        actor: &Actor,
        task_id: &str,
        expected_revision: i64,
    ) -> Result<AgentTask, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let task = load_task_by_id(&tx, task_id)?;
        verify_actor_thread_scope_tx(&tx, actor, &task.thread_id, now_ms, true)?;
        if !actor.is_human()
            && task.source_principal != actor.principal()
            && task.target_principal != actor.principal()
        {
            return Err(ContextError::denied("actor cannot cancel this task"));
        }
        if task.revision != expected_revision
            || !task.status.can_transition_to(TaskStatus::Cancelled)
        {
            return Err(ContextError::conflict(
                "cannot cancel task in current state",
            ));
        }
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE task_attempt SET is_active=0 WHERE task_id=?1 AND is_active=1",
            rusqlite::params![task_id],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE agent_task SET status='cancelled', cancel_requested=1, revision=revision+1,
             lease_expires_ms=NULL, updated_revision=?1 WHERE id=?2",
            rusqlite::params![rev, task_id],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            task_id,
            actor.principal(),
            Some(task.status),
            TaskStatus::Cancelled,
            task.active_fencing_token,
            None,
            now_ms,
            rev,
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }

    pub(crate) fn transition_task_simple(
        &mut self,
        actor: &Actor,
        task_id: &str,
        expected_revision: i64,
        from: TaskStatus,
        to: TaskStatus,
        note: Option<&str>,
    ) -> Result<AgentTask, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let task = load_task_by_id(&tx, task_id)?;
        verify_actor_thread_scope_tx(&tx, actor, &task.thread_id, now_ms, true)?;
        if task.status != from || task.revision != expected_revision || !from.can_transition_to(to)
        {
            return Err(ContextError::conflict("task transition conflict"));
        }
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE agent_task SET status=?1, revision=revision+1, updated_revision=?2
             WHERE id=?3 AND status=?4 AND revision=?5",
            rusqlite::params![to.as_str(), rev, task_id, from.as_str(), expected_revision],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            task_id,
            actor.principal(),
            Some(from),
            to,
            task.active_fencing_token,
            note,
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(task.thread_id.as_str()),
            task_id,
            to.as_str(),
        )?;
        invalidate_summary_cache_tx(&tx, task.thread_id.as_str())?;
        let out = load_task_by_id(&tx, task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(out)
    }
}
