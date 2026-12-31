use rusqlite::OptionalExtension;

use crate::context::{ContextError, ContextStore, check_no_secrets};
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};

use super::fts::insert_conversation_fts_tx;
use super::types::{CaptureMessageInput, ConversationSharingScope};

impl ContextStore {
    pub fn capture_conversation_messages_batch(
        &mut self,
        inputs: Vec<CaptureMessageInput>,
    ) -> Result<usize, ContextError> {
        if inputs.is_empty() {
            return Ok(0);
        }
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(crate::context::error::map_sqlite_error)?;
        let mut inserted = 0usize;
        for input in inputs {
            if input.body.is_empty() || input.body.len() > 256 * 1024 {
                return Err(ContextError::too_large("batch message size invalid"));
            }
            check_no_secrets(&input.body)?;
            let (session_id, provider_id, sharing_scope): (String, String, String) = tx
                .query_row(
                    "SELECT c.session_id,c.provider_id,c.sharing_scope FROM conversation c
                     JOIN runtime_session s ON s.session_id=c.session_id AND s.workspace_id=c.workspace_id
                     WHERE c.workspace_id=?1 AND c.conversation_id=?2 AND c.deleted_ms IS NULL AND s.ended_at IS NULL",
                    rusqlite::params![workspace_id.as_str(), input.conversation_id.as_str()],
                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
                )
                .map_err(crate::context::error::map_sqlite_error)?;
            let dup: Option<i64> = tx
                .query_row(
                    "SELECT 1 FROM capture_receipt WHERE provider_id=?1 AND session_id=?2 AND source_event_id=?3",
                    rusqlite::params![provider_id, session_id, input.source_event_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(crate::context::error::map_sqlite_error)?;
            if dup.is_some() {
                continue;
            }
            let seq: i64 = tx
                .query_row(
                    "SELECT COALESCE(MAX(sequence_no)+1,0) FROM conversation_message WHERE conversation_id=?1",
                    [input.conversation_id.as_str()],
                    |row| row.get(0),
                )
                .map_err(crate::context::error::map_sqlite_error)?;
            tx.execute(
                "INSERT INTO conversation_message(message_id,conversation_id,session_id,agent_instance_id,sequence_no,role,source_timestamp_ms,current_revision,delivery_state)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,1,'available')",
                rusqlite::params![
                    input.message_id.as_str(),
                    input.conversation_id.as_str(),
                    session_id,
                    input.agent_instance_id.as_ref().map(crate::context::AgentInstanceId::as_str),
                    seq,
                    input.role.as_str(),
                    input.source_timestamp
                ],
            )
            .map_err(crate::context::error::map_sqlite_error)?;
            tx.execute(
                "INSERT INTO message_revision(message_id,revision_no,body,completion_state,capture_method,capture_confidence,source_event_id,captured_ms)
                 VALUES(?1,1,?2,?3,?4,?5,?6,?7)",
                rusqlite::params![
                    input.message_id.as_str(),
                    input.body,
                    input.completion.as_str(),
                    input.capture_method.as_str(),
                    input.confidence.as_str(),
                    input.source_event_id,
                    input.captured_at
                ],
            )
            .map_err(crate::context::error::map_sqlite_error)?;
            tx.execute(
                "INSERT INTO capture_receipt(provider_id,session_id,source_event_id,message_id,revision_no,received_ms)
                 VALUES(?1,?2,?3,?4,1,?5)",
                rusqlite::params![
                    provider_id,
                    session_id,
                    input.source_event_id,
                    input.message_id.as_str(),
                    input.captured_at
                ],
            )
            .map_err(crate::context::error::map_sqlite_error)?;
            insert_conversation_fts_tx(
                &tx,
                workspace_id.as_str(),
                input.conversation_id.as_str(),
                input.message_id.as_str(),
                input.role.as_str(),
                &input.body,
            )?;
            tx.execute(
                "UPDATE conversation SET last_activity_ms=MAX(last_activity_ms,?1) WHERE conversation_id=?2",
                rusqlite::params![input.captured_at, input.conversation_id.as_str()],
            )
            .map_err(crate::context::error::map_sqlite_error)?;
            tx.execute(
                "UPDATE runtime_session SET last_seen_at=MAX(last_seen_at,?1) WHERE workspace_id=?2 AND session_id=?3",
                rusqlite::params![input.captured_at, workspace_id.as_str(), session_id],
            )
            .map_err(crate::context::error::map_sqlite_error)?;
            let payload = serde_json::json!({
                "conversation_id": input.conversation_id.as_str(),
                "message_id": input.message_id.as_str(),
                "revision": 1,
                "role": input.role,
                "completion": input.completion,
            })
            .to_string();
            append_runtime_event_tx(
                &tx,
                &workspace_id,
                AppendRuntimeEvent {
                    aggregate_id: input.message_id.to_string(),
                    aggregate_revision: 1,
                    actor_id: input.agent_instance_id.as_ref().map(ToString::to_string),
                    session_id: Some(crate::context::SessionId::parse(session_id)?),
                    event_type: "MessageBatchCaptured".into(),
                    schema_version: 1,
                    occurred_at: input.captured_at,
                    correlation_id: Some(input.conversation_id.to_string()),
                    causation_id: None,
                    idempotency_key: None,
                    payload_json: payload,
                    visibility: EventVisibility::from_conversation_scope(
                        ConversationSharingScope::parse(&sharing_scope)?,
                    ),
                },
            )?;
            inserted += 1;
        }
        tx.commit()
            .map_err(crate::context::error::map_sqlite_error)?;
        Ok(inserted)
    }
}
