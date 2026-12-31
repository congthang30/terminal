use serde_json::to_string;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::{ContextStore, WorkspaceId};
use crate::shared_runtime::identity::{AgentInstanceRecord, RegisterAgentInstance};

impl ContextStore {
    pub fn register_agent_instance(
        &mut self,
        input: RegisterAgentInstance,
    ) -> Result<AgentInstanceRecord, ContextError> {
        validate_registration(&input)?;
        let workspace_id = self.workspace_id().clone();
        let created_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        insert_agent(&tx, &workspace_id, &input, created_ms)?;
        insert_instance(&tx, &workspace_id, &input)?;
        let row = read_instance(&tx, &workspace_id, &input.instance_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(row)
    }

    pub fn get_agent_instance(
        &self,
        instance_id: &crate::context::AgentInstanceId,
    ) -> Result<AgentInstanceRecord, ContextError> {
        read_instance(&self.conn, self.workspace_id(), instance_id)
    }
}

fn validate_registration(input: &RegisterAgentInstance) -> Result<(), ContextError> {
    if input.display_name.trim().is_empty()
        || input.display_name.len() > 160
        || input.terminal_id.is_empty()
        || input.terminal_id.len() > 160
        || input.display_name.chars().any(char::is_control)
        || input.terminal_id.chars().any(char::is_control)
        || input.now_ms < 0
    {
        return Err(ContextError::invalid("agent registration fields invalid"));
    }
    Ok(())
}

fn insert_agent(
    tx: &rusqlite::Transaction<'_>,
    workspace_id: &WorkspaceId,
    input: &RegisterAgentInstance,
    created_ms: i64,
) -> Result<(), ContextError> {
    let inserted = tx
        .execute(
            "INSERT INTO agent_registry(agent_id,workspace_id,provider_id,display_name,created_ms)
         VALUES(?1,?2,?3,?4,?5) ON CONFLICT(agent_id) DO NOTHING",
            rusqlite::params![
                input.agent_id.as_str(),
                workspace_id.as_str(),
                input.provider_id.as_str(),
                input.display_name,
                created_ms
            ],
        )
        .map_err(map_sqlite_error)?;
    if inserted == 1 {
        return Ok(());
    }
    let existing: (String, String) = tx
        .query_row(
            "SELECT workspace_id,provider_id FROM agent_registry WHERE agent_id=?1",
            rusqlite::params![input.agent_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(map_sqlite_error)?;
    if existing.0 != workspace_id.as_str() || existing.1 != input.provider_id.as_str() {
        return Err(ContextError::conflict(
            "agent identity already belongs to another scope",
        ));
    }
    tx.execute(
        "UPDATE agent_registry SET display_name=?1 WHERE agent_id=?2",
        rusqlite::params![input.display_name, input.agent_id.as_str()],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

fn insert_instance(
    tx: &rusqlite::Transaction<'_>,
    workspace_id: &WorkspaceId,
    input: &RegisterAgentInstance,
) -> Result<(), ContextError> {
    let capabilities = to_string(&input.capabilities)
        .map_err(|_| ContextError::invalid("capability encoding failed"))?;
    let permissions = to_string(&input.permission_scope)
        .map_err(|_| ContextError::invalid("permission encoding failed"))?;
    tx.execute(
        "INSERT INTO agent_instance(instance_id,workspace_id,agent_id,terminal_id,capabilities_json,
         permission_scope_json,last_seen_at,runtime_status)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(instance_id) DO UPDATE SET terminal_id=excluded.terminal_id,
         capabilities_json=excluded.capabilities_json,permission_scope_json=excluded.permission_scope_json,
         last_seen_at=excluded.last_seen_at,runtime_status=excluded.runtime_status
         WHERE agent_instance.workspace_id=excluded.workspace_id AND agent_instance.agent_id=excluded.agent_id",
        rusqlite::params![input.instance_id.as_str(), workspace_id.as_str(), input.agent_id.as_str(), input.terminal_id, capabilities, permissions, input.now_ms, input.runtime_status.as_str()],
    ).map_err(map_sqlite_error)?;
    let matches: bool = tx.query_row(
        "SELECT EXISTS(SELECT 1 FROM agent_instance WHERE instance_id=?1 AND workspace_id=?2 AND agent_id=?3)",
        rusqlite::params![input.instance_id.as_str(), workspace_id.as_str(), input.agent_id.as_str()],
        |row| row.get(0),
    ).map_err(map_sqlite_error)?;
    if matches {
        Ok(())
    } else {
        Err(ContextError::conflict("agent instance identity conflict"))
    }
}

fn read_instance(
    conn: &rusqlite::Connection,
    workspace_id: &WorkspaceId,
    instance_id: &crate::context::AgentInstanceId,
) -> Result<AgentInstanceRecord, ContextError> {
    conn.query_row(
        "SELECT i.workspace_id,a.agent_id,i.instance_id,a.provider_id,a.display_name,i.terminal_id,
         i.capabilities_json,i.permission_scope_json,i.current_thread_id,i.current_task_id,
         i.runtime_status,i.last_seen_at,
         i.last_delivered_revision,i.last_acknowledged_revision
         FROM agent_instance i JOIN agent_registry a ON a.agent_id=i.agent_id
         WHERE i.workspace_id=?1 AND i.instance_id=?2",
        rusqlite::params![workspace_id.as_str(), instance_id.as_str()],
        |row| {
            let capabilities: String = row.get(6)?;
            let permission_scope: String = row.get(7)?;
            let runtime_status: String = row.get(10)?;
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, String>(5)?,
                capabilities,
                permission_scope,
                row.get::<_, Option<String>>(8)?,
                row.get::<_, Option<String>>(9)?,
                runtime_status,
                row.get::<_, i64>(11)?,
                row.get::<_, i64>(12)?,
                row.get::<_, i64>(13)?,
            ))
        },
    )
    .map_err(map_sqlite_error)
    .and_then(decode_agent_instance)
}

type AgentInstanceRow = (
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

fn decode_agent_instance(row: AgentInstanceRow) -> Result<AgentInstanceRecord, ContextError> {
    let permission_scope = serde_json::from_str(&row.7)
        .map_err(|_| ContextError::invalid("stored permission scope invalid"))?;
    let capabilities = serde_json::from_str(&row.6)
        .map_err(|_| ContextError::invalid("stored capabilities invalid"))?;
    let status = serde_json::from_str(&format!("\"{}\"", row.10))
        .map_err(|_| ContextError::invalid("stored runtime status invalid"))?;
    Ok(AgentInstanceRecord {
        workspace_id: WorkspaceId::parse(row.0)?,
        agent_id: crate::context::AgentId::parse(row.1)?,
        instance_id: crate::context::AgentInstanceId::parse(row.2)?,
        provider_id: crate::context::ProviderId::parse(row.3)?,
        display_name: row.4,
        terminal_id: row.5,
        capabilities,
        permission_scope,
        current_thread_id: row.8.map(crate::context::ThreadId::parse).transpose()?,
        current_task_id: row.9,
        runtime_status: status,
        last_seen_at: row.11,
        last_delivered_revision: row.12,
        last_acknowledged_revision: row.13,
    })
}
