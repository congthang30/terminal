use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{AgentInstanceId, ConnectionId, ConversationKey, GrantId, ThreadId};
use crate::context::policy::{
    Actor, ActorKind, GrantBinding, GrantScope, validate_grant_active, validate_grant_creation,
};
use crate::context::store::{
    ContextStore, WorkspaceState, allocate_revision_tx, emit_notice_tx, read_workspace_state,
};
use crate::context::store_grants_row::{load_grant_by_id, parse_grant_row};

#[derive(Debug, Clone)]
pub struct CreateGrantInput {
    pub thread_id: ThreadId,
    pub principal: String,
    pub instance_id: AgentInstanceId,
    pub connection_id: ConnectionId,
    pub conversation_key: Option<ConversationKey>,
    pub scope: GrantScope,
    pub ttl_ms: i64,
}

impl ContextStore {
    pub fn grant_access(&mut self, input: CreateGrantInput) -> Result<GrantBinding, ContextError> {
        if input.ttl_ms <= 0 {
            return Err(ContextError::invalid("grant ttl must be positive"));
        }
        validate_grant_creation(&input.scope, input.conversation_key.as_ref())?;
        let now_ms = self.now_ms();
        let grant_id = GrantId::generate()?;
        let scope_json = serde_json::to_string(&input.scope)
            .map_err(|_| ContextError::invalid("scope encode failed"))?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let ws = read_workspace_state(&tx)?;
        if !ws.enabled {
            return Err(ContextError::denied("workspace shared context disabled"));
        }
        let archived: i32 = tx
            .query_row(
                "SELECT archived FROM thread WHERE id=?1",
                rusqlite::params![input.thread_id.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| ContextError::not_found("thread not found"))?;
        if archived != 0 {
            return Err(ContextError::denied(
                "cannot grant access to archived thread",
            ));
        }
        let next_epoch: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(binding_epoch), 0) + 1 FROM grant_binding WHERE instance_id=?1",
                rusqlite::params![input.instance_id.as_str()],
                |r| r.get(0),
            )
            .map_err(map_sqlite_error)?;
        let rev = allocate_revision_tx(&tx)?;
        let expires_ms = now_ms.saturating_add(input.ttl_ms);
        tx.execute(
            "INSERT INTO grant_binding(
               id,thread_id,principal,instance_id,connection_id,conversation_key,
               binding_epoch,policy_epoch,scope_json,expires_ms,revoked_ms
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,NULL)",
            rusqlite::params![
                grant_id.as_str(),
                input.thread_id.as_str(),
                input.principal,
                input.instance_id.as_str(),
                input.connection_id.as_str(),
                input.conversation_key.as_ref().map(ConversationKey::as_str),
                next_epoch,
                ws.policy_epoch,
                scope_json,
                expires_ms,
            ],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE thread SET last_changed_revision=?1 WHERE id=?2",
            rusqlite::params![rev, input.thread_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(input.thread_id.as_str()),
            grant_id.as_str(),
            "grant_created",
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(GrantBinding {
            id: grant_id,
            thread_id: input.thread_id,
            principal: input.principal,
            instance_id: input.instance_id,
            connection_id: input.connection_id,
            conversation_key: input.conversation_key,
            binding_epoch: next_epoch,
            policy_epoch: ws.policy_epoch,
            scope: input.scope,
            expires_ms,
            revoked_ms: None,
        })
    }

    pub fn revoke_grant(&mut self, grant_id: &GrantId) -> Result<bool, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let thread_id: Option<String> = tx
            .query_row(
                "SELECT thread_id FROM grant_binding WHERE id=?1 AND revoked_ms IS NULL",
                rusqlite::params![grant_id.as_str()],
                |r| r.get(0),
            )
            .ok();
        let Some(tid) = thread_id else {
            return Ok(false);
        };
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE grant_binding SET revoked_ms=?1 WHERE id=?2",
            rusqlite::params![now_ms, grant_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE thread SET last_changed_revision=?1 WHERE id=?2",
            rusqlite::params![rev, tid],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(&tx, rev, 0, Some(&tid), grant_id.as_str(), "grant_revoked")?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(true)
    }

    pub fn revoke_instance_grants(
        &mut self,
        instance_id: &AgentInstanceId,
    ) -> Result<usize, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let count = tx
            .execute(
                "UPDATE grant_binding SET revoked_ms=?1 WHERE instance_id=?2 AND revoked_ms IS NULL",
                rusqlite::params![now_ms, instance_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        if count > 0 {
            let rev = allocate_revision_tx(&tx)?;
            emit_notice_tx(&tx, rev, 0, None, instance_id.as_str(), "instance_revoked")?;
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(count)
    }

    pub fn list_active_grants(&self) -> Result<Vec<GrantBinding>, ContextError> {
        let now_ms = self.now_ms();
        let ws = read_workspace_state(&self.conn)?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,thread_id,principal,instance_id,connection_id,conversation_key,
                        binding_epoch,policy_epoch,scope_json,expires_ms,revoked_ms
                 FROM grant_binding
                 WHERE revoked_ms IS NULL AND expires_ms > ?1 AND policy_epoch = ?2
                 ORDER BY expires_ms DESC",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![now_ms, ws.policy_epoch], parse_grant_row)
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(map_sqlite_error)??);
        }
        Ok(out)
    }
}

pub(crate) fn verify_actor_scope(
    conn: &Connection,
    actor: &Actor,
    thread_id: &ThreadId,
    now_ms: i64,
    require_writable_thread: bool,
) -> Result<(WorkspaceState, Option<GrantBinding>), ContextError> {
    let ws = read_workspace_state(conn)?;
    if !ws.enabled && !actor.is_human() {
        return Err(ContextError::denied("workspace shared context disabled"));
    }
    let archived: i32 = conn
        .query_row(
            "SELECT archived FROM thread WHERE id=?1",
            rusqlite::params![thread_id.as_str()],
            |r| r.get(0),
        )
        .map_err(|_| ContextError::not_found("thread not found"))?;
    if require_writable_thread && archived != 0 {
        return Err(ContextError::denied("archived thread is read-only"));
    }
    let ActorKind::BoundAgent { grant_id, .. } = &actor.kind else {
        return Ok((ws, None));
    };
    if archived != 0 {
        return Err(ContextError::denied("archived thread grants are revoked"));
    }
    let Some(grant) = load_grant_by_id(conn, grant_id)? else {
        return Err(ContextError::unbound("grant not found"));
    };
    if &grant.thread_id != thread_id {
        return Err(ContextError::denied(
            "grant does not cover requested thread",
        ));
    }
    validate_grant_active(&grant, actor, ws.policy_epoch, now_ms)?;
    Ok((ws, Some(grant)))
}

pub(crate) fn consume_single_doc_grant_tx(
    tx: &Transaction<'_>,
    grant: &GrantBinding,
) -> Result<(), ContextError> {
    let old_json = serde_json::to_string(&grant.scope)
        .map_err(|_| ContextError::invalid("scope encode failed"))?;
    let mut updated = grant.scope.clone();
    updated.single_doc_consumed = true;
    let new_json = serde_json::to_string(&updated)
        .map_err(|_| ContextError::invalid("scope encode failed"))?;
    let changed = tx
        .execute(
            "UPDATE grant_binding SET scope_json=?1 WHERE id=?2 AND scope_json=?3",
            rusqlite::params![new_json, grant.id.as_str(), old_json],
        )
        .map_err(map_sqlite_error)?;
    if changed != 1 {
        return Err(ContextError::denied(
            "single-document grant already consumed",
        ));
    }
    let rev = allocate_revision_tx(tx)?;
    emit_notice_tx(
        tx,
        rev,
        0,
        Some(grant.thread_id.as_str()),
        grant.id.as_str(),
        "grant_consumed",
    )?;
    Ok(())
}

pub(crate) fn verify_actor_thread_scope_tx(
    conn: &Connection,
    actor: &Actor,
    thread_id: &ThreadId,
    now_ms: i64,
    require_write: bool,
) -> Result<(), ContextError> {
    let (_, grant) = verify_actor_scope(conn, actor, thread_id, now_ms, require_write)?;
    if let Some(g) = grant {
        if g.scope.single_doc_ref.is_some() {
            return Err(ContextError::denied(
                "single-document grant cannot access thread tasks or claims",
            ));
        }
        if require_write && g.scope.allowed_write_kinds.is_empty() {
            return Err(ContextError::denied(
                "read-only grant cannot mutate thread tasks or file claims",
            ));
        }
    }
    Ok(())
}

impl ContextStore {
    pub fn verify_actor_thread_access(
        &self,
        actor: &Actor,
        thread_id: &ThreadId,
        require_write: bool,
    ) -> Result<(), ContextError> {
        verify_actor_thread_scope_tx(&self.conn, actor, thread_id, self.now_ms(), require_write)
    }
}
