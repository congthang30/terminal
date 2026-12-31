use rusqlite::{Connection, Transaction};

use crate::context::entry::EntryRef;
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::handoff::{AgentTask, TaskPriority, TaskStatus};
use crate::context::identity::ThreadId;

#[allow(
    clippy::too_many_arguments,
    reason = "inserts full audit row into task_event table"
)]
pub(crate) fn record_task_event_tx(
    tx: &Transaction<'_>,
    task_id: &str,
    actor_principal: &str,
    from_status: Option<TaskStatus>,
    to_status: TaskStatus,
    fencing_token: i64,
    note: Option<&str>,
    now_ms: i64,
    rev: i64,
) -> Result<(), ContextError> {
    tx.execute(
        "INSERT INTO task_event(
           task_id,actor_principal,from_status,to_status,fencing_token,note,created_ms,workspace_revision
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
        rusqlite::params![
            task_id,
            actor_principal,
            from_status.map(TaskStatus::as_str),
            to_status.as_str(),
            fencing_token,
            note,
            now_ms,
            rev,
        ],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

pub(crate) fn load_task_by_id(conn: &Connection, task_id: &str) -> Result<AgentTask, ContextError> {
    let mut stmt = conn
        .prepare(
            "SELECT id,thread_id,parent_task_id,lineage_root_id,hop_depth,dedupe_key,
                    source_principal,target_principal,target_instance,description,priority,
                    context_refs_json,artifact_refs_json,expected_output,acceptance_criteria,
                    status,revision,active_fencing_token,lease_expires_ms,cancel_requested,
                    result_entry_id,review_entry_id,created_ms,expires_ms
             FROM agent_task WHERE id=?1",
        )
        .map_err(map_sqlite_error)?;
    let mut rows = stmt
        .query(rusqlite::params![task_id])
        .map_err(map_sqlite_error)?;
    let Some(r) = rows.next().map_err(map_sqlite_error)? else {
        return Err(ContextError::not_found("task not found"));
    };
    let refs_raw: String = r.get(11).map_err(map_sqlite_error)?;
    let arts_raw: String = r.get(12).map_err(map_sqlite_error)?;
    let context_refs: Vec<EntryRef> = serde_json::from_str(&refs_raw)
        .map_err(|_| ContextError::incompatible("corrupt task refs"))?;
    let artifact_refs: Vec<String> = serde_json::from_str(&arts_raw)
        .map_err(|_| ContextError::incompatible("corrupt artifact refs"))?;
    Ok(AgentTask {
        id: r.get(0).map_err(map_sqlite_error)?,
        thread_id: ThreadId::parse(r.get::<_, String>(1).map_err(map_sqlite_error)?)?,
        parent_task_id: r.get(2).map_err(map_sqlite_error)?,
        lineage_root_id: r.get(3).map_err(map_sqlite_error)?,
        hop_depth: r.get(4).map_err(map_sqlite_error)?,
        dedupe_key: r.get(5).map_err(map_sqlite_error)?,
        source_principal: r.get(6).map_err(map_sqlite_error)?,
        target_principal: r.get(7).map_err(map_sqlite_error)?,
        target_instance: r.get(8).map_err(map_sqlite_error)?,
        description: r.get(9).map_err(map_sqlite_error)?,
        priority: TaskPriority::parse_str(&r.get::<_, String>(10).map_err(map_sqlite_error)?)?,
        context_refs,
        artifact_refs,
        expected_output: r.get(13).map_err(map_sqlite_error)?,
        acceptance_criteria: r.get(14).map_err(map_sqlite_error)?,
        status: TaskStatus::parse_str(&r.get::<_, String>(15).map_err(map_sqlite_error)?)?,
        revision: r.get(16).map_err(map_sqlite_error)?,
        active_fencing_token: r.get(17).map_err(map_sqlite_error)?,
        lease_expires_ms: r.get(18).map_err(map_sqlite_error)?,
        cancel_requested: r.get::<_, i32>(19).map_err(map_sqlite_error)? != 0,
        result_entry_id: r.get(20).map_err(map_sqlite_error)?,
        review_entry_id: r.get(21).map_err(map_sqlite_error)?,
        created_ms: r.get(22).map_err(map_sqlite_error)?,
        expires_ms: r.get(23).map_err(map_sqlite_error)?,
    })
}
