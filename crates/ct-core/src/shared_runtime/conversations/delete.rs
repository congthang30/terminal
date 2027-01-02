use rusqlite::OptionalExtension;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::{
    AgentInstanceId, CATALOG_DB_FILENAME, ContextClock, ContextStore, ConversationId, MessageId,
    WorkspaceSessionCatalog, session_id_from_db_path, workspace_dir_from_db_path,
};
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};

use super::fts::{backfill_conversation_fts_tx, delete_conversation_fts_tx, delete_message_fts_tx};

impl ContextStore {
    pub fn delete_conversation(
        &mut self,
        conversation_id: &ConversationId,
        requesting_instance_id: Option<&AgentInstanceId>,
        now_ms: i64,
    ) -> Result<bool, ContextError> {
        if now_ms < 0 {
            return Err(ContextError::invalid("deletion timestamp invalid"));
        }
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let meta: Option<(String, String, Option<String>)> = tx
            .query_row(
                "SELECT s.instance_id, s.provider_id, c.provider_conversation_id FROM conversation c
                 JOIN runtime_session s ON s.session_id=c.session_id
                 WHERE c.workspace_id=?1 AND c.conversation_id=?2 AND c.deleted_ms IS NULL",
                rusqlite::params![workspace_id.as_str(), conversation_id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        let Some((owner_instance, provider_id, native_conv_id)) = meta else {
            return Ok(false);
        };
        if let Some(requester) = requesting_instance_id
            && requester.as_str() != owner_instance
        {
            return Err(ContextError::denied(
                "only owner or human operator can delete conversation",
            ));
        }
        tx.execute(
            "UPDATE conversation SET deleted_ms=?1 WHERE workspace_id=?2 AND conversation_id=?3",
            rusqlite::params![now_ms, workspace_id.as_str(), conversation_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE conversation_message SET deleted_ms=?1 WHERE conversation_id=?2 AND deleted_ms IS NULL",
            rusqlite::params![now_ms, conversation_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE message_revision SET body='[deleted]'
             WHERE message_id IN (SELECT message_id FROM conversation_message WHERE conversation_id=?1)",
            rusqlite::params![conversation_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        delete_conversation_fts_tx(&tx, conversation_id.as_str())?;
        let payload = serde_json::json!({
            "conversation_id": conversation_id.as_str(),
            "deleted_ms": now_ms,
        })
        .to_string();
        append_runtime_event_tx(
            &tx,
            &workspace_id,
            AppendRuntimeEvent {
                aggregate_id: conversation_id.to_string(),
                aggregate_revision: 1,
                actor_id: requesting_instance_id.map(ToString::to_string),
                session_id: None,
                event_type: "ConversationDeleted".into(),
                schema_version: 1,
                occurred_at: now_ms,
                correlation_id: Some(conversation_id.to_string()),
                causation_id: None,
                idempotency_key: Some(format!("conversation-deleted:{conversation_id}")),
                payload_json: payload,
                visibility: EventVisibility::WorkspaceShared,
            },
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        if let Some(native_id) = native_conv_id
            && let Some(db_path) = self.db_path()
            && let Some(ws_dir) = workspace_dir_from_db_path(db_path)
            && ws_dir.join(CATALOG_DB_FILENAME).is_file()
            && let Ok(mut cat) =
                WorkspaceSessionCatalog::open(&ws_dir, workspace_id, ContextClock::System)
        {
            let sid = session_id_from_db_path(db_path);
            if let Err(err) =
                cat.mark_native_conversation_deleted(&provider_id, &native_id, &sid, now_ms)
            {
                tracing::debug!(error = %err, "native conversation tombstone skipped");
            }
        }
        Ok(true)
    }

    pub fn delete_conversation_message(
        &mut self,
        message_id: &MessageId,
        requesting_instance_id: Option<&AgentInstanceId>,
        now_ms: i64,
    ) -> Result<bool, ContextError> {
        if now_ms < 0 {
            return Err(ContextError::invalid("deletion timestamp invalid"));
        }
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let row: Option<(String, String)> = tx
            .query_row(
                "SELECT m.conversation_id,s.instance_id FROM conversation_message m
                 JOIN conversation c ON c.conversation_id=m.conversation_id
                 JOIN runtime_session s ON s.session_id=c.session_id
                 WHERE c.workspace_id=?1 AND m.message_id=?2 AND m.deleted_ms IS NULL",
                rusqlite::params![workspace_id.as_str(), message_id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        let Some((conversation_id, owner_instance)) = row else {
            return Ok(false);
        };
        if let Some(requester) = requesting_instance_id
            && requester.as_str() != owner_instance
        {
            return Err(ContextError::denied(
                "only owner or human operator can delete message",
            ));
        }
        tx.execute(
            "UPDATE conversation_message SET deleted_ms=?1 WHERE message_id=?2",
            rusqlite::params![now_ms, message_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE message_revision SET body='[deleted]' WHERE message_id=?1",
            rusqlite::params![message_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        delete_message_fts_tx(&tx, message_id.as_str())?;
        let payload = serde_json::json!({
            "conversation_id": conversation_id,
            "message_id": message_id.as_str(),
            "deleted_ms": now_ms,
        })
        .to_string();
        append_runtime_event_tx(
            &tx,
            &workspace_id,
            AppendRuntimeEvent {
                aggregate_id: message_id.to_string(),
                aggregate_revision: 1,
                actor_id: requesting_instance_id.map(ToString::to_string),
                session_id: None,
                event_type: "MessageDeleted".into(),
                schema_version: 1,
                occurred_at: now_ms,
                correlation_id: Some(conversation_id),
                causation_id: None,
                idempotency_key: Some(format!("message-deleted:{message_id}")),
                payload_json: payload,
                visibility: EventVisibility::WorkspaceShared,
            },
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(true)
    }

    pub fn rebuild_conversation_search_index(&mut self) -> Result<usize, ContextError> {
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let count = backfill_conversation_fts_tx(&tx)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(count)
    }
}
