use rusqlite::{Transaction, TransactionBehavior};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::handoff::{
    AgentTask, CreateTaskInput, MAX_HANDOFF_DEPTH, TaskEvent, TaskStatus,
};
use crate::context::identity::{ThreadId, generate_opaque_id};
use crate::context::safety::{MAX_SUMMARY_CHARS, check_no_secrets, validate_optional_text};
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};
use crate::context::store_handoff_row::{load_task_by_id, record_task_event_tx};

impl ContextStore {
    pub fn create_task_draft(&mut self, input: CreateTaskInput) -> Result<AgentTask, ContextError> {
        check_no_secrets(&input.description)?;
        let Some(clean_desc) =
            validate_optional_text(Some(&input.description), MAX_SUMMARY_CHARS, "description")?
        else {
            return Err(ContextError::invalid("task description cannot be empty"));
        };
        if input.offer_ttl_ms <= 0 {
            return Err(ContextError::invalid("offer ttl must be positive"));
        }
        let expected_output = validate_optional_text(
            input.expected_output.as_deref(),
            MAX_SUMMARY_CHARS,
            "expected_output",
        )?;
        let acceptance = validate_optional_text(
            input.acceptance_criteria.as_deref(),
            MAX_SUMMARY_CHARS,
            "acceptance_criteria",
        )?;
        let mut sorted_refs = input.context_refs.clone();
        sorted_refs.sort();
        sorted_refs.dedup();
        let refs_json = serde_json::to_string(&sorted_refs)
            .map_err(|_| ContextError::invalid("refs encode failed"))?;
        let artifacts_json = serde_json::to_string(&input.artifact_refs)
            .map_err(|_| ContextError::invalid("artifacts encode failed"))?;

        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;

        if let Some(ref key) = input.dedupe_key
            && let Some(existing) = find_task_by_dedupe_tx(&tx, &input.thread_id, key)?
        {
            tx.commit().map_err(map_sqlite_error)?;
            return Ok(existing);
        }

        let task_id = generate_opaque_id("tsk", 10)?;
        let (lineage_root_id, hop_depth) = resolve_lineage_and_cycle_tx(
            &tx,
            &input.thread_id,
            input.parent_task_id.as_deref(),
            &task_id,
            &input.target_principal,
            &refs_json,
        )?;
        let rev = allocate_revision_tx(&tx)?;
        let expires_ms = now_ms.saturating_add(input.offer_ttl_ms);

        tx.execute(
            "INSERT INTO agent_task(
               id,thread_id,parent_task_id,lineage_root_id,hop_depth,dedupe_key,
               source_principal,target_principal,target_instance,description,priority,
               context_refs_json,artifact_refs_json,expected_output,acceptance_criteria,
               status,revision,active_fencing_token,lease_expires_ms,cancel_requested,
               result_entry_id,review_entry_id,created_ms,expires_ms,updated_revision
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,'draft',1,0,NULL,0,NULL,NULL,?16,?17,?18)",
            rusqlite::params![
                task_id,
                input.thread_id.as_str(),
                input.parent_task_id,
                lineage_root_id,
                hop_depth,
                input.dedupe_key,
                input.source_principal,
                input.target_principal,
                input.target_instance,
                clean_desc,
                input.priority.as_str(),
                refs_json,
                artifacts_json,
                expected_output,
                acceptance,
                now_ms,
                expires_ms,
                rev,
            ],
        )
        .map_err(map_sqlite_error)?;
        record_task_event_tx(
            &tx,
            &task_id,
            &input.source_principal,
            None,
            TaskStatus::Draft,
            0,
            None,
            now_ms,
            rev,
        )?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(input.thread_id.as_str()),
            &task_id,
            "task_created",
        )?;
        let created = load_task_by_id(&tx, &task_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(created)
    }

    pub fn get_task(&self, task_id: &str) -> Result<AgentTask, ContextError> {
        load_task_by_id(&self.conn, task_id)
    }

    pub fn list_tasks(&self, thread_id: &ThreadId) -> Result<Vec<AgentTask>, ContextError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id FROM agent_task WHERE thread_id=?1 ORDER BY updated_revision DESC, id ASC",
            )
            .map_err(map_sqlite_error)?;
        let ids = stmt
            .query_map(rusqlite::params![thread_id.as_str()], |r| {
                r.get::<_, String>(0)
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in ids {
            let id = item.map_err(map_sqlite_error)?;
            out.push(load_task_by_id(&self.conn, &id)?);
        }
        Ok(out)
    }

    pub fn list_task_events(&self, task_id: &str) -> Result<Vec<TaskEvent>, ContextError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,task_id,actor_principal,from_status,to_status,fencing_token,note,created_ms,workspace_revision
                 FROM task_event WHERE task_id=?1 ORDER BY id ASC",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![task_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in rows {
            let row = item.map_err(map_sqlite_error)?;
            let from_status = match row.3 {
                Some(ref raw) => Some(TaskStatus::parse_str(raw)?),
                None => None,
            };
            out.push(TaskEvent {
                id: row.0,
                task_id: row.1,
                actor_principal: row.2,
                from_status,
                to_status: TaskStatus::parse_str(&row.4)?,
                fencing_token: row.5,
                note: row.6,
                created_ms: row.7,
                workspace_revision: row.8,
            });
        }
        Ok(out)
    }
}

fn find_task_by_dedupe_tx(
    tx: &Transaction<'_>,
    thread_id: &ThreadId,
    dedupe_key: &str,
) -> Result<Option<AgentTask>, ContextError> {
    let id: Option<String> = tx
        .query_row(
            "SELECT id FROM agent_task WHERE thread_id=?1 AND dedupe_key=?2",
            rusqlite::params![thread_id.as_str(), dedupe_key],
            |r| r.get(0),
        )
        .ok();
    match id {
        Some(tid) => Ok(Some(load_task_by_id(tx, &tid)?)),
        None => Ok(None),
    }
}

fn resolve_lineage_and_cycle_tx(
    tx: &Transaction<'_>,
    thread_id: &ThreadId,
    parent_task_id: Option<&str>,
    new_task_id: &str,
    target_principal: &str,
    refs_json: &str,
) -> Result<(String, i32), ContextError> {
    let Some(parent_id) = parent_task_id else {
        return Ok((new_task_id.to_string(), 0));
    };
    let (lineage, depth): (String, i32) = tx
        .query_row(
            "SELECT lineage_root_id, hop_depth FROM agent_task WHERE id=?1 AND thread_id=?2",
            rusqlite::params![parent_id, thread_id.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(|_| ContextError::not_found("parent task not found"))?;
    let next_depth = depth + 1;
    if next_depth > MAX_HANDOFF_DEPTH {
        return Err(ContextError::conflict("maximum handoff depth exceeded"));
    }
    let cycle_count: i64 = tx
        .query_row(
            "SELECT COUNT(1) FROM agent_task
             WHERE lineage_root_id=?1 AND target_principal=?2 AND context_refs_json=?3",
            rusqlite::params![lineage, target_principal, refs_json],
            |r| r.get(0),
        )
        .map_err(map_sqlite_error)?;
    if cycle_count > 0 {
        return Err(ContextError::conflict(
            "handoff cycle detected on same lineage, target, and refs",
        ));
    }
    Ok((lineage, next_depth))
}
