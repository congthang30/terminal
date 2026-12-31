use rusqlite::OptionalExtension;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::{AgentId, AgentInstanceId, ContextStore, ProviderId, ThreadId, WorkspaceId};
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};
use crate::shared_runtime::identity::{AgentInstanceRecord, AgentPermissionScope};

impl ContextStore {
    pub fn list_agent_instances(&self) -> Result<Vec<AgentInstanceRecord>, ContextError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT i.workspace_id,a.agent_id,i.instance_id,a.provider_id,a.display_name,
                 i.terminal_id,i.capabilities_json,i.permission_scope_json,i.current_thread_id,
                 i.current_task_id,i.runtime_status,i.last_seen_at,i.last_delivered_revision,
                 i.last_acknowledged_revision
                 FROM agent_instance i JOIN agent_registry a ON a.agent_id=i.agent_id
                 WHERE i.workspace_id=?1 ORDER BY i.last_seen_at DESC,i.instance_id",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map([self.workspace_id().as_str()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, Option<String>>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, String>(10)?,
                    row.get::<_, i64>(11)?,
                    row.get::<_, i64>(12)?,
                    row.get::<_, i64>(13)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
            out.push(decode_instance_row(r)?);
        }
        Ok(out)
    }

    pub fn update_agent_permission_scope(
        &mut self,
        instance_id: &AgentInstanceId,
        new_scope: AgentPermissionScope,
        now_ms: i64,
    ) -> Result<AgentInstanceRecord, ContextError> {
        if now_ms < 0 {
            return Err(ContextError::invalid("timestamp cannot be negative"));
        }
        let scope_json = serde_json::to_string(&new_scope)
            .map_err(|_| ContextError::invalid("permission encoding failed"))?;
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let updated = tx
            .execute(
                "UPDATE agent_instance SET permission_scope_json=?1,last_seen_at=MAX(last_seen_at,?2)
                 WHERE workspace_id=?3 AND instance_id=?4",
                rusqlite::params![scope_json, now_ms, workspace_id.as_str(), instance_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        if updated != 1 {
            return Err(ContextError::not_found("agent instance not found"));
        }
        let payload = serde_json::json!({
            "instance_id": instance_id.as_str(),
            "permission_scope": new_scope.as_str(),
        })
        .to_string();
        append_runtime_event_tx(
            &tx,
            &workspace_id,
            AppendRuntimeEvent {
                aggregate_id: instance_id.to_string(),
                aggregate_revision: 1,
                actor_id: Some(instance_id.to_string()),
                session_id: None,
                event_type: "PermissionChanged".into(),
                schema_version: 1,
                occurred_at: now_ms,
                correlation_id: None,
                causation_id: None,
                idempotency_key: None,
                payload_json: payload,
                visibility: EventVisibility::WorkspaceShared,
            },
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        self.get_agent_instance(instance_id)
    }

    pub fn update_agent_thread(
        &mut self,
        instance_id: &AgentInstanceId,
        thread_id: Option<&ThreadId>,
        now_ms: i64,
    ) -> Result<AgentInstanceRecord, ContextError> {
        let updated = self
            .conn
            .execute(
                "UPDATE agent_instance SET current_thread_id=?1,last_seen_at=MAX(last_seen_at,?2)
                 WHERE workspace_id=?3 AND instance_id=?4",
                rusqlite::params![
                    thread_id.map(ThreadId::as_str),
                    now_ms,
                    self.workspace_id().as_str(),
                    instance_id.as_str()
                ],
            )
            .map_err(map_sqlite_error)?;
        if updated != 1 {
            return Err(ContextError::not_found("agent instance not found"));
        }
        self.get_agent_instance(instance_id)
    }

    pub fn update_agent_delivery_revisions(
        &mut self,
        instance_id: &AgentInstanceId,
        delivered_rev: i64,
        acknowledged_rev: Option<i64>,
        now_ms: i64,
    ) -> Result<AgentInstanceRecord, ContextError> {
        if delivered_rev < 0 || acknowledged_rev.is_some_and(|r| r < 0 || r > delivered_rev) {
            return Err(ContextError::invalid("invalid delivery revision values"));
        }
        let existing_ack: Option<i64> = self
            .conn
            .query_row(
                "SELECT last_acknowledged_revision FROM agent_instance WHERE workspace_id=?1 AND instance_id=?2",
                rusqlite::params![self.workspace_id().as_str(), instance_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        let Some(cur_ack) = existing_ack else {
            return Err(ContextError::not_found("agent instance not found"));
        };
        let next_ack = acknowledged_rev.unwrap_or(cur_ack).min(delivered_rev);
        self.conn
            .execute(
                "UPDATE agent_instance SET last_delivered_revision=MAX(last_delivered_revision,?1),
                 last_acknowledged_revision=MAX(last_acknowledged_revision,?2),last_seen_at=MAX(last_seen_at,?3)
                 WHERE workspace_id=?4 AND instance_id=?5",
                rusqlite::params![
                    delivered_rev,
                    next_ack,
                    now_ms,
                    self.workspace_id().as_str(),
                    instance_id.as_str()
                ],
            )
            .map_err(map_sqlite_error)?;
        self.get_agent_instance(instance_id)
    }
}

type InstanceRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    Option<String>,
    String,
    i64,
    i64,
    i64,
);

fn decode_instance_row(row: InstanceRow) -> Result<AgentInstanceRecord, ContextError> {
    let capabilities = serde_json::from_str(&row.6)
        .map_err(|_| ContextError::invalid("stored capabilities invalid"))?;
    let permission_scope = serde_json::from_str(&row.7)
        .map_err(|_| ContextError::invalid("stored permission scope invalid"))?;
    let runtime_status = serde_json::from_str(&format!("\"{}\"", row.10))
        .map_err(|_| ContextError::invalid("stored runtime status invalid"))?;
    Ok(AgentInstanceRecord {
        workspace_id: WorkspaceId::parse(row.0)?,
        agent_id: AgentId::parse(row.1)?,
        instance_id: AgentInstanceId::parse(row.2)?,
        provider_id: ProviderId::parse(row.3)?,
        display_name: row.4,
        terminal_id: row.5,
        capabilities,
        permission_scope,
        current_thread_id: row.8.map(ThreadId::parse).transpose()?,
        current_task_id: row.9,
        runtime_status,
        last_seen_at: row.11,
        last_delivered_revision: row.12,
        last_acknowledged_revision: row.13,
    })
}
