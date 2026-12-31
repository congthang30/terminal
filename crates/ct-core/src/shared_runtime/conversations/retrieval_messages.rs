use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::context::error::map_sqlite_error;
use crate::context::{
    AgentInstanceId, ContextError, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    ThreadId,
};

use super::decode::{parse_completion, parse_role};
use super::retrieval::can_read_conversation_scope;
use super::retrieval_query::{RetrievedConversationMessage, load_reader_scope};
use super::retrieval_types::MAX_CONVERSATION_PAGE_SIZE;
use super::types::{ConversationRole, ConversationSharingScope, MessageCompletionState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestMessageQuery {
    pub requesting_instance_id: AgentInstanceId,
    pub provider_id: Option<ProviderId>,
    pub owner_instance_id: Option<AgentInstanceId>,
    pub thread_id: Option<ThreadId>,
    pub role: Option<ConversationRole>,
    pub completed_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LastMessagesQuery {
    pub requesting_instance_id: AgentInstanceId,
    pub conversation_id: Option<ConversationId>,
    pub provider_id: Option<ProviderId>,
    pub owner_instance_id: Option<AgentInstanceId>,
    pub thread_id: Option<ThreadId>,
    pub role: Option<ConversationRole>,
    pub completed_only: bool,
    pub limit: usize,
}

impl ContextStore {
    pub fn get_message_by_id(
        &self,
        message_id: &MessageId,
        requesting_instance_id: &AgentInstanceId,
    ) -> Result<RetrievedConversationMessage, ContextError> {
        let reader = load_reader_scope(self, requesting_instance_id)?;
        let row = self
            .conn
            .query_row(
                "SELECT m.message_id,m.conversation_id,m.session_id,s.instance_id,a.display_name,
                 c.provider_id,c.sharing_scope,c.thread_id,m.sequence_no,m.role,
                 m.source_timestamp_ms,r.captured_ms,m.current_revision,r.body,r.completion_state
                 FROM conversation_message m
                 JOIN conversation c ON c.conversation_id=m.conversation_id
                 JOIN runtime_session s ON s.session_id=c.session_id
                 JOIN agent_instance i ON i.instance_id=s.instance_id
                 JOIN agent_registry a ON a.agent_id=i.agent_id
                 JOIN message_revision r ON r.message_id=m.message_id AND r.revision_no=m.current_revision
                 WHERE c.workspace_id=?1 AND m.message_id=?2 AND c.deleted_ms IS NULL AND m.deleted_ms IS NULL",
                rusqlite::params![self.workspace_id().as_str(), message_id.as_str()],
                read_message_row,
            )
            .optional()
            .map_err(map_sqlite_error)?;
        let Some(r) = row else {
            return Err(ContextError::denied("message is unavailable"));
        };
        let scope = ConversationSharingScope::parse(&r.6)?;
        if !can_read_conversation_scope(
            &r.3,
            requesting_instance_id.as_str(),
            scope,
            r.7.as_deref(),
            &reader.0,
            reader.1.as_deref(),
        ) {
            return Err(ContextError::denied(
                "agent permission does not allow reading this message",
            ));
        }
        decode_retrieved_message(r)
    }

    pub fn get_latest_message(
        &self,
        query: LatestMessageQuery,
    ) -> Result<Option<RetrievedConversationMessage>, ContextError> {
        let msgs = self.get_last_n_messages(LastMessagesQuery {
            requesting_instance_id: query.requesting_instance_id,
            conversation_id: None,
            provider_id: query.provider_id,
            owner_instance_id: query.owner_instance_id,
            thread_id: query.thread_id,
            role: query.role,
            completed_only: query.completed_only,
            limit: 1,
        })?;
        Ok(msgs.into_iter().last())
    }

    pub fn get_last_n_messages(
        &self,
        query: LastMessagesQuery,
    ) -> Result<Vec<RetrievedConversationMessage>, ContextError> {
        if query.limit == 0 || query.limit > MAX_CONVERSATION_PAGE_SIZE {
            return Err(ContextError::invalid("last_n_messages limit invalid"));
        }
        let reader = load_reader_scope(self, &query.requesting_instance_id)?;
        let ws = self.workspace_id().as_str();
        let rows: Vec<FullMessageRow> = if let Some(ref cid) = query.conversation_id {
            let fetch = (query.limit.saturating_mul(4)).clamp(20, 400) as i64;
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT m.message_id,m.conversation_id,m.session_id,s.instance_id,a.display_name,
                     c.provider_id,c.sharing_scope,c.thread_id,m.sequence_no,m.role,
                     m.source_timestamp_ms,r.captured_ms,m.current_revision,r.body,r.completion_state
                     FROM conversation_message m
                     JOIN conversation c ON c.conversation_id=m.conversation_id
                     JOIN runtime_session s ON s.session_id=c.session_id
                     JOIN agent_instance i ON i.instance_id=s.instance_id
                     JOIN agent_registry a ON a.agent_id=i.agent_id
                     JOIN message_revision r ON r.message_id=m.message_id AND r.revision_no=m.current_revision
                     WHERE c.workspace_id=?1 AND m.conversation_id=?2
                       AND c.deleted_ms IS NULL AND m.deleted_ms IS NULL
                     ORDER BY m.sequence_no DESC LIMIT ?3",
                )
                .map_err(map_sqlite_error)?;
            let mapped = stmt
                .query_map(rusqlite::params![ws, cid.as_str(), fetch], read_message_row)
                .map_err(map_sqlite_error)?;
            mapped
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_sqlite_error)?
        } else {
            let fetch = (query.limit.saturating_mul(8)).clamp(40, 800) as i64;
            let mut stmt = self
                .conn
                .prepare(
                    "SELECT m.message_id,m.conversation_id,m.session_id,s.instance_id,a.display_name,
                     c.provider_id,c.sharing_scope,c.thread_id,m.sequence_no,m.role,
                     m.source_timestamp_ms,r.captured_ms,m.current_revision,r.body,r.completion_state
                     FROM conversation_message m
                     JOIN conversation c ON c.conversation_id=m.conversation_id
                     JOIN runtime_session s ON s.session_id=c.session_id
                     JOIN agent_instance i ON i.instance_id=s.instance_id
                     JOIN agent_registry a ON a.agent_id=i.agent_id
                     JOIN message_revision r ON r.message_id=m.message_id AND r.revision_no=m.current_revision
                     WHERE c.workspace_id=?1 AND c.deleted_ms IS NULL AND m.deleted_ms IS NULL
                     ORDER BY r.captured_ms DESC,m.sequence_no DESC LIMIT ?2",
                )
                .map_err(map_sqlite_error)?;
            let mapped = stmt
                .query_map(rusqlite::params![ws, fetch], read_message_row)
                .map_err(map_sqlite_error)?;
            mapped
                .collect::<Result<Vec<_>, _>>()
                .map_err(map_sqlite_error)?
        };
        let mut out = Vec::new();
        for r in rows {
            let scope = ConversationSharingScope::parse(&r.6)?;
            if !can_read_conversation_scope(
                &r.3,
                query.requesting_instance_id.as_str(),
                scope,
                r.7.as_deref(),
                &reader.0,
                reader.1.as_deref(),
            ) {
                continue;
            }
            let role = parse_role(&r.9)?;
            let completion = parse_completion(&r.14)?;
            if !matches_msg_filter(&query, &r.1, &r.5, &r.3, r.7.as_deref(), role, completion) {
                continue;
            }
            out.push(decode_retrieved_message(r)?);
            if out.len() >= query.limit {
                break;
            }
        }
        out.reverse();
        Ok(out)
    }
}

type FullMessageRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    Option<String>,
    i64,
    String,
    Option<i64>,
    i64,
    i64,
    String,
    String,
);

fn read_message_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<FullMessageRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
        row.get(8)?,
        row.get(9)?,
        row.get(10)?,
        row.get(11)?,
        row.get(12)?,
        row.get(13)?,
        row.get(14)?,
    ))
}

fn decode_retrieved_message(
    r: FullMessageRow,
) -> Result<RetrievedConversationMessage, ContextError> {
    Ok(RetrievedConversationMessage {
        message_id: MessageId::parse(r.0)?,
        conversation_id: ConversationId::parse(r.1)?,
        session_id: SessionId::parse(r.2)?,
        owner_instance_id: AgentInstanceId::parse(r.3)?,
        owner_display_name: r.4,
        provider_id: ProviderId::parse(r.5)?,
        sequence: r.8,
        role: parse_role(&r.9)?,
        source_timestamp: r.10,
        captured_at: r.11,
        revision: r.12,
        body: r.13,
        completion: parse_completion(&r.14)?,
    })
}

fn matches_msg_filter(
    q: &LastMessagesQuery,
    conv_id: &str,
    provider: &str,
    owner: &str,
    thread: Option<&str>,
    role: ConversationRole,
    completion: MessageCompletionState,
) -> bool {
    if q.conversation_id
        .as_ref()
        .is_some_and(|c| c.as_str() != conv_id)
    {
        return false;
    }
    if q.provider_id
        .as_ref()
        .is_some_and(|p| p.as_str() != provider)
    {
        return false;
    }
    if q.owner_instance_id
        .as_ref()
        .is_some_and(|o| o.as_str() != owner)
    {
        return false;
    }
    if q.thread_id
        .as_ref()
        .is_some_and(|t| Some(t.as_str()) != thread)
    {
        return false;
    }
    if q.role.is_some_and(|expected| expected != role) {
        return false;
    }
    if q.completed_only && completion != MessageCompletionState::Final {
        return false;
    }
    true
}
