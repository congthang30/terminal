use crate::context::{ContextError, ContextStore, ProviderId, ThreadId};
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};

use super::types::*;

impl ContextStore {
    pub(crate) fn conversation_was_deleted(
        &self,
        id: &crate::context::ConversationId,
    ) -> Result<bool, ContextError> {
        self.conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM conversation
             WHERE workspace_id=?1 AND conversation_id=?2 AND deleted_ms IS NOT NULL)",
                rusqlite::params![self.workspace_id().as_str(), id.as_str()],
                |row| row.get(0),
            )
            .map_err(crate::context::error::map_sqlite_error)
    }

    pub fn create_conversation(
        &mut self,
        input: CreateConversationInput,
    ) -> Result<ConversationRecord, ContextError> {
        validate_conversation_input(&input)?;
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(crate::context::error::map_sqlite_error)?;
        let (provider_id, identity_status, permission, current_thread, owner_id): (String, String, String, Option<String>, String) = tx.query_row(
            "SELECT s.provider_id,s.native_identity_status,i.permission_scope_json,i.current_thread_id,s.instance_id
             FROM runtime_session s JOIN agent_instance i ON i.workspace_id=s.workspace_id AND i.instance_id=s.instance_id
             WHERE s.workspace_id=?1 AND s.session_id=?2 AND s.ended_at IS NULL",
            rusqlite::params![workspace_id.as_str(), input.session_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
        ).map_err(crate::context::error::map_sqlite_error)?;
        let payload_json = serde_json::json!({
            "conversation_id": input.conversation_id.as_str(),
            "provider_id": provider_id,
            "sharing_scope": input.sharing_scope.as_str(),
        })
        .to_string();
        append_runtime_event_tx(
            &tx,
            &workspace_id,
            AppendRuntimeEvent {
                aggregate_id: input.conversation_id.to_string(),
                aggregate_revision: 1,
                actor_id: Some(owner_id),
                session_id: Some(input.session_id.clone()),
                event_type: "ConversationCreated".into(),
                schema_version: 1,
                occurred_at: input.started_at,
                correlation_id: Some(input.conversation_id.to_string()),
                causation_id: None,
                idempotency_key: Some(format!("conversation-created:{}", input.conversation_id)),
                payload_json,
                visibility: EventVisibility::from_conversation_scope(input.sharing_scope),
            },
        )?;
        if input.sharing_scope != ConversationSharingScope::Private && identity_status != "verified"
        {
            return Err(ContextError::denied(
                "shared conversation requires verified native session identity",
            ));
        }
        authorize_capture_scope(
            input.sharing_scope,
            &permission,
            input.thread_id.as_ref(),
            current_thread.as_deref(),
        )?;
        tx.execute(
            "INSERT INTO conversation(conversation_id,workspace_id,session_id,provider_id,provider_conversation_id,thread_id,sharing_scope,started_ms,last_activity_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?8)",
            rusqlite::params![input.conversation_id.as_str(), workspace_id.as_str(), input.session_id.as_str(), provider_id,
                input.provider_conversation_id, input.thread_id.as_ref().map(ThreadId::as_str), input.sharing_scope.as_str(), input.started_at],
        ).map_err(crate::context::error::map_sqlite_error)?;
        let record = ConversationRecord {
            conversation_id: input.conversation_id,
            workspace_id,
            session_id: input.session_id,
            provider_id: ProviderId::parse(provider_id)?,
            provider_conversation_id: input.provider_conversation_id,
            thread_id: input.thread_id,
            sharing_scope: input.sharing_scope,
            started_at: input.started_at,
            last_activity_at: input.started_at,
        };
        tx.commit()
            .map_err(crate::context::error::map_sqlite_error)?;
        Ok(record)
    }
}

fn validate_conversation_input(input: &CreateConversationInput) -> Result<(), ContextError> {
    if input.started_at < 0 {
        return Err(ContextError::invalid("conversation timestamp invalid"));
    }
    if input
        .provider_conversation_id
        .as_ref()
        .is_some_and(|v| v.is_empty() || v.len() > 512 || v.chars().any(char::is_control))
    {
        return Err(ContextError::invalid(
            "provider conversation identity invalid",
        ));
    }
    Ok(())
}

fn authorize_capture_scope(
    scope: ConversationSharingScope,
    permission_json: &str,
    thread_id: Option<&ThreadId>,
    agent_thread_id: Option<&str>,
) -> Result<(), ContextError> {
    if scope == ConversationSharingScope::Private {
        return Ok(());
    }
    let permission: String = serde_json::from_str(permission_json)
        .map_err(|_| ContextError::incompatible("stored agent permission scope invalid"))?;
    let allowed = match scope {
        ConversationSharingScope::Private => true,
        ConversationSharingScope::TaskShared => false,
        ConversationSharingScope::ThreadShared => {
            thread_id.is_some_and(|thread| Some(thread.as_str()) == agent_thread_id)
                && matches!(
                    permission.as_str(),
                    "thread_shared" | "workspace_shared" | "full_conversation_shared"
                )
        }
        ConversationSharingScope::WorkspaceShared => {
            matches!(
                permission.as_str(),
                "workspace_shared" | "full_conversation_shared"
            )
        }
        ConversationSharingScope::FullConversationShared => {
            permission == "full_conversation_shared"
        }
    };
    if allowed {
        Ok(())
    } else {
        Err(ContextError::denied(
            "agent permission does not allow conversation sharing",
        ))
    }
}
