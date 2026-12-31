use rusqlite::OptionalExtension;

use super::decode::{parse_completion, parse_confidence, parse_method, parse_role};
use super::fts::{insert_conversation_fts_tx, upsert_conversation_fts_tx};
use super::types::*;
use crate::context::{
    AgentInstanceId, ContextError, ContextStore, ConversationId, MessageId, SessionId, WorkspaceId,
    check_no_secrets,
};
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};

impl ContextStore {
    pub fn capture_conversation_message(
        &mut self,
        input: CaptureMessageInput,
    ) -> Result<CapturedMessageRecord, ContextError> {
        validate_capture_input(&input)?;
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(crate::context::error::map_sqlite_error)?;
        let (session_id, provider_id, sharing_scope): (String, String, String) = tx.query_row(
            "SELECT c.session_id,c.provider_id,c.sharing_scope FROM conversation c
             JOIN runtime_session s ON s.session_id=c.session_id AND s.workspace_id=c.workspace_id
             WHERE c.workspace_id=?1 AND c.conversation_id=?2 AND c.deleted_ms IS NULL AND s.ended_at IS NULL",
            rusqlite::params![workspace_id.as_str(), input.conversation_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).map_err(crate::context::error::map_sqlite_error)?;
        let duplicate: Option<(String, i64)> = tx.query_row(
            "SELECT message_id,revision_no FROM capture_receipt WHERE provider_id=?1 AND session_id=?2 AND source_event_id=?3",
            rusqlite::params![provider_id, session_id, input.source_event_id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        ).optional().map_err(crate::context::error::map_sqlite_error)?;
        if let Some((message_id, revision)) = duplicate {
            if message_id != input.message_id.as_str() {
                return Err(ContextError::conflict(
                    "source event was already captured for another message",
                ));
            }
            let mut record =
                read_captured_revision(&tx, &workspace_id, &input.message_id, revision)?;
            if record.body != input.body || record.completion != input.completion {
                return Err(ContextError::conflict(
                    "duplicate source event has different content",
                ));
            }
            record.was_duplicate = true;
            tx.commit()
                .map_err(crate::context::error::map_sqlite_error)?;
            return Ok(record);
        }
        if sharing_scope != ConversationSharingScope::Private.as_str() {
            let identity_status: String = tx.query_row(
                "SELECT native_identity_status FROM runtime_session WHERE workspace_id=?1 AND session_id=?2",
                rusqlite::params![workspace_id.as_str(), session_id], |row| row.get(0),
            ).map_err(crate::context::error::map_sqlite_error)?;
            if identity_status != "verified" {
                return Err(ContextError::denied(
                    "shared conversation identity is no longer verified",
                ));
            }
        }
        if let Some(instance_id) = &input.agent_instance_id {
            let owner: Option<String> = tx.query_row(
                "SELECT instance_id FROM runtime_session WHERE workspace_id=?1 AND session_id=?2 AND instance_id=?3",
                rusqlite::params![workspace_id.as_str(), session_id, instance_id.as_str()], |row| row.get(0),
            ).optional().map_err(crate::context::error::map_sqlite_error)?;
            if owner.is_none() {
                return Err(ContextError::denied(
                    "message agent does not own this session",
                ));
            }
        }
        let existing: Option<(i64, i64, String, String)> = tx.query_row(
            "SELECT m.sequence_no,m.current_revision,m.role,r.completion_state FROM conversation_message m
             JOIN message_revision r ON r.message_id=m.message_id AND r.revision_no=m.current_revision
             WHERE m.conversation_id=?1 AND m.message_id=?2 AND m.deleted_ms IS NULL",
            rusqlite::params![input.conversation_id.as_str(), input.message_id.as_str()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        ).optional().map_err(crate::context::error::map_sqlite_error)?;
        let has_existing = existing.is_some();
        let (sequence, revision) = if let Some((sequence, current_revision, role, completion)) =
            existing
        {
            if role != input.role.as_str() {
                return Err(ContextError::conflict(
                    "message role cannot change across revisions",
                ));
            }
            if completion == MessageCompletionState::Final.as_str()
                && matches!(
                    input.completion,
                    MessageCompletionState::Partial | MessageCompletionState::Interrupted
                )
            {
                return Err(ContextError::stale_version(
                    "completed message cannot return to an incomplete state",
                ));
            }
            (sequence, current_revision + 1)
        } else {
            let sequence: i64 = tx.query_row(
                "SELECT COALESCE(MAX(sequence_no)+1,0) FROM conversation_message WHERE conversation_id=?1",
                rusqlite::params![input.conversation_id.as_str()], |row| row.get(0),
            ).map_err(crate::context::error::map_sqlite_error)?;
            tx.execute(
                "INSERT INTO conversation_message(message_id,conversation_id,session_id,agent_instance_id,sequence_no,role,source_timestamp_ms,current_revision,delivery_state)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,1,'available')",
                rusqlite::params![input.message_id.as_str(), input.conversation_id.as_str(), session_id, input.agent_instance_id.as_ref().map(AgentInstanceId::as_str), sequence,
                    input.role.as_str(), input.source_timestamp],
            ).map_err(crate::context::error::map_sqlite_error)?;
            (sequence, 1)
        };
        tx.execute(
            "INSERT INTO message_revision(message_id,revision_no,body,completion_state,capture_method,capture_confidence,source_event_id,captured_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
            rusqlite::params![input.message_id.as_str(), revision, input.body, input.completion.as_str(), input.capture_method.as_str(), input.confidence.as_str(), input.source_event_id, input.captured_at],
        ).map_err(crate::context::error::map_sqlite_error)?;
        if has_existing {
            tx.execute(
                "UPDATE conversation_message SET current_revision=?1 WHERE message_id=?2",
                rusqlite::params![revision, input.message_id.as_str()],
            )
            .map_err(crate::context::error::map_sqlite_error)?;
        }
        tx.execute(
            "INSERT INTO capture_receipt(provider_id,session_id,source_event_id,message_id,revision_no,received_ms) VALUES(?1,?2,?3,?4,?5,?6)",
            rusqlite::params![provider_id, session_id, input.source_event_id, input.message_id.as_str(), revision, input.captured_at],
        ).map_err(crate::context::error::map_sqlite_error)?;
        if has_existing {
            upsert_conversation_fts_tx(
                &tx,
                workspace_id.as_str(),
                input.conversation_id.as_str(),
                input.message_id.as_str(),
                input.role.as_str(),
                &input.body,
            )?;
        } else {
            insert_conversation_fts_tx(
                &tx,
                workspace_id.as_str(),
                input.conversation_id.as_str(),
                input.message_id.as_str(),
                input.role.as_str(),
                &input.body,
            )?;
        }
        tx.execute("UPDATE conversation SET last_activity_ms=MAX(last_activity_ms,?1) WHERE conversation_id=?2", rusqlite::params![input.captured_at, input.conversation_id.as_str()])
            .map_err(crate::context::error::map_sqlite_error)?;
        tx.execute("UPDATE runtime_session SET last_seen_at=MAX(last_seen_at,?1) WHERE workspace_id=?2 AND session_id=?3", rusqlite::params![input.captured_at, workspace_id.as_str(), session_id])
            .map_err(crate::context::error::map_sqlite_error)?;
        let event_payload = serde_json::json!({
            "conversation_id": input.conversation_id.as_str(),
            "message_id": input.message_id.as_str(),
            "revision": revision,
            "role": input.role,
            "completion": input.completion,
            "capture_method": input.capture_method,
        })
        .to_string();
        append_runtime_event_tx(
            &tx,
            &workspace_id,
            AppendRuntimeEvent {
                aggregate_id: input.message_id.to_string(),
                aggregate_revision: revision,
                actor_id: input.agent_instance_id.as_ref().map(ToString::to_string),
                session_id: Some(SessionId::parse(session_id.clone())?),
                event_type: capture_event_type(input.role, input.completion).into(),
                schema_version: 1,
                occurred_at: input.captured_at,
                correlation_id: Some(input.conversation_id.to_string()),
                causation_id: None,
                idempotency_key: None,
                payload_json: event_payload,
                visibility: EventVisibility::from_conversation_scope(
                    ConversationSharingScope::parse(&sharing_scope)?,
                ),
            },
        )?;
        tx.commit()
            .map_err(crate::context::error::map_sqlite_error)?;
        Ok(CapturedMessageRecord {
            message_id: input.message_id,
            conversation_id: input.conversation_id,
            session_id: SessionId::parse(session_id)?,
            sequence,
            role: input.role,
            revision,
            body: input.body,
            completion: input.completion,
            capture_method: input.capture_method,
            confidence: input.confidence,
            source_event_id: input.source_event_id,
            captured_at: input.captured_at,
            was_duplicate: false,
        })
    }
}

fn capture_event_type(role: ConversationRole, completion: MessageCompletionState) -> &'static str {
    match (role, completion) {
        (ConversationRole::User, _) => "UserMessageCaptured",
        (ConversationRole::Assistant, MessageCompletionState::Final) => "AssistantMessageCompleted",
        (ConversationRole::Assistant, _) => "AssistantMessagePartial",
        (ConversationRole::ToolSummary, _) => "ToolSummaryCaptured",
    }
}

fn validate_capture_input(input: &CaptureMessageInput) -> Result<(), ContextError> {
    if input.body.is_empty() || input.body.len() > 256 * 1024 {
        return Err(ContextError::too_large(
            "captured message must be 1 byte to 256 KiB",
        ));
    }
    check_no_secrets(&input.body)?;
    if input.source_event_id.is_empty()
        || input.source_event_id.len() > 512
        || input.source_event_id.chars().any(char::is_control)
    {
        return Err(ContextError::invalid("source event identity invalid"));
    }
    if input.captured_at < 0 || input.source_timestamp.is_some_and(|time| time < 0) {
        return Err(ContextError::invalid("message timestamp invalid"));
    }
    Ok(())
}

fn read_captured_revision(
    conn: &rusqlite::Connection,
    workspace_id: &WorkspaceId,
    message_id: &MessageId,
    revision: i64,
) -> Result<CapturedMessageRecord, ContextError> {
    let row = conn.query_row(
        "SELECT m.conversation_id,m.session_id,m.sequence_no,m.role,r.revision_no,r.body,r.completion_state,r.capture_method,r.capture_confidence,r.source_event_id,r.captured_ms
         FROM conversation_message m JOIN conversation c ON c.conversation_id=m.conversation_id JOIN message_revision r ON r.message_id=m.message_id
         WHERE c.workspace_id=?1 AND m.message_id=?2 AND r.revision_no=?3",
        rusqlite::params![workspace_id.as_str(), message_id.as_str(), revision],
        |row| Ok((row.get::<_, String>(0)?,row.get::<_, String>(1)?,row.get::<_, i64>(2)?,row.get::<_, String>(3)?,row.get::<_, i64>(4)?,row.get::<_, String>(5)?,row.get::<_, String>(6)?,row.get::<_, String>(7)?,row.get::<_, String>(8)?,row.get::<_, String>(9)?,row.get::<_, i64>(10)?)),
    ).map_err(crate::context::error::map_sqlite_error)?;
    Ok(CapturedMessageRecord {
        message_id: message_id.clone(),
        conversation_id: ConversationId::parse(row.0)?,
        session_id: SessionId::parse(row.1)?,
        sequence: row.2,
        role: parse_role(&row.3)?,
        revision: row.4,
        body: row.5,
        completion: parse_completion(&row.6)?,
        capture_method: parse_method(&row.7)?,
        confidence: parse_confidence(&row.8)?,
        source_event_id: row.9,
        captured_at: row.10,
        was_duplicate: false,
    })
}
