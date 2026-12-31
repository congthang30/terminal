use rusqlite::Connection;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{AgentInstanceId, ConnectionId, ConversationKey, GrantId, ThreadId};
use crate::context::policy::{GrantBinding, GrantScope};

pub(crate) fn load_grant_by_id(
    conn: &Connection,
    grant_id: &GrantId,
) -> Result<Option<GrantBinding>, ContextError> {
    let mut stmt = conn
        .prepare(
            "SELECT id,thread_id,principal,instance_id,connection_id,conversation_key,
                    binding_epoch,policy_epoch,scope_json,expires_ms,revoked_ms
             FROM grant_binding WHERE id=?1",
        )
        .map_err(map_sqlite_error)?;
    let mut rows = stmt
        .query(rusqlite::params![grant_id.as_str()])
        .map_err(map_sqlite_error)?;
    let Some(row) = rows.next().map_err(map_sqlite_error)? else {
        return Ok(None);
    };
    Ok(Some(parse_grant_row(row).map_err(map_sqlite_error)??))
}

pub(crate) fn parse_grant_row(
    row: &rusqlite::Row<'_>,
) -> rusqlite::Result<Result<GrantBinding, ContextError>> {
    let id: String = row.get(0)?;
    let thread_id: String = row.get(1)?;
    let principal: String = row.get(2)?;
    let instance_id: String = row.get(3)?;
    let connection_id: String = row.get(4)?;
    let conversation_key: Option<String> = row.get(5)?;
    let binding_epoch: i64 = row.get(6)?;
    let policy_epoch: i64 = row.get(7)?;
    let scope_json: String = row.get(8)?;
    let expires_ms: i64 = row.get(9)?;
    let revoked_ms: Option<i64> = row.get(10)?;
    Ok(build_grant_binding(
        id,
        thread_id,
        principal,
        instance_id,
        connection_id,
        conversation_key,
        binding_epoch,
        policy_epoch,
        scope_json,
        expires_ms,
        revoked_ms,
    ))
}

#[allow(
    clippy::too_many_arguments,
    reason = "maps all columns of grant_binding table row"
)]
fn build_grant_binding(
    id: String,
    thread_id: String,
    principal: String,
    instance_id: String,
    connection_id: String,
    conversation_key: Option<String>,
    binding_epoch: i64,
    policy_epoch: i64,
    scope_json: String,
    expires_ms: i64,
    revoked_ms: Option<i64>,
) -> Result<GrantBinding, ContextError> {
    let conv = match conversation_key {
        Some(raw) => Some(ConversationKey::parse(raw)?),
        None => None,
    };
    let scope: GrantScope = serde_json::from_str(&scope_json)
        .map_err(|_| ContextError::incompatible("corrupt grant scope json"))?;
    Ok(GrantBinding {
        id: GrantId::parse(id)?,
        thread_id: ThreadId::parse(thread_id)?,
        principal,
        instance_id: AgentInstanceId::parse(instance_id)?,
        connection_id: ConnectionId::parse(connection_id)?,
        conversation_key: conv,
        binding_epoch,
        policy_epoch,
        scope,
        expires_ms,
        revoked_ms,
    })
}

impl crate::context::store::ContextStore {
    pub fn verify_active_grant(
        &self,
        grant_id: &GrantId,
        actor: &crate::context::policy::Actor,
    ) -> Result<GrantBinding, ContextError> {
        let ws = self.workspace_state()?;
        if !ws.enabled {
            return Err(ContextError::denied("workspace shared context disabled"));
        }
        let grant = load_grant_by_id(&self.conn, grant_id)?
            .ok_or_else(|| ContextError::denied("grant not found"))?;
        crate::context::policy::validate_grant_active(
            &grant,
            actor,
            ws.policy_epoch,
            self.now_ms(),
        )?;
        Ok(grant)
    }

    pub fn verify_active_grant_instance(
        &self,
        grant_id: &GrantId,
        actor: &crate::context::policy::Actor,
    ) -> Result<AgentInstanceId, ContextError> {
        Ok(self.verify_active_grant(grant_id, actor)?.instance_id)
    }

    pub fn revoke_all_active_grants(&mut self) -> Result<usize, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let revoked = tx
            .execute(
                "UPDATE grant_binding SET revoked_ms=?1 WHERE revoked_ms IS NULL",
                rusqlite::params![now_ms],
            )
            .map_err(map_sqlite_error)?;
        if revoked > 0 {
            let rev = crate::context::store::allocate_revision_tx(&tx)?;
            crate::context::store::emit_notice_tx(
                &tx,
                rev,
                0,
                None,
                "mcp_disabled",
                "grants_revoked_mcp_off",
            )?;
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(revoked)
    }

    pub(crate) fn register_grant_agent_instance(
        &mut self,
        instance_id: AgentInstanceId,
        provider: Option<crate::context::ProviderId>,
        display_name: String,
        terminal_id: String,
        thread_id: ThreadId,
        is_single_doc: bool,
    ) -> Result<(), ContextError> {
        let now_ms = self.now_ms();
        let prov = provider.unwrap_or_else(|| {
            crate::context::ProviderId::parse("agent").unwrap_or_else(|_| unreachable!())
        });
        let permission_scope = if is_single_doc {
            crate::shared_runtime::AgentPermissionScope::Private
        } else {
            crate::shared_runtime::AgentPermissionScope::ThreadShared
        };
        self.register_agent_instance(crate::shared_runtime::RegisterAgentInstance {
            agent_id: crate::context::AgentId::generate()?,
            instance_id: instance_id.clone(),
            provider_id: prov,
            display_name,
            terminal_id,
            capabilities: Vec::new(),
            permission_scope,
            runtime_status: crate::shared_runtime::AgentRuntimeStatus::Active,
            now_ms,
        })?;
        let _ = self.update_agent_thread(&instance_id, Some(&thread_id), now_ms)?;
        Ok(())
    }
}
