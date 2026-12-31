use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::context::error::map_sqlite_error;
use crate::context::{
    AgentInstanceId, ContextError, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    ThreadId,
};

use super::retrieval::can_read_conversation_scope;
use super::retrieval_types::MAX_CONVERSATION_PAGE_SIZE;
use super::types::{ConversationRole, ConversationSharingScope, MessageCompletionState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationListFilter {
    pub requesting_instance_id: AgentInstanceId,
    pub provider_id: Option<ProviderId>,
    pub owner_instance_id: Option<AgentInstanceId>,
    pub thread_id: Option<ThreadId>,
    pub since_ms: Option<i64>,
    pub until_ms: Option<i64>,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizedConversationSummary {
    pub conversation_id: ConversationId,
    pub session_id: SessionId,
    pub owner_instance_id: AgentInstanceId,
    pub owner_display_name: String,
    pub provider_id: ProviderId,
    pub thread_id: Option<ThreadId>,
    pub sharing_scope: ConversationSharingScope,
    pub started_at: i64,
    pub last_activity_at: i64,
    pub message_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetrievedConversationMessage {
    pub message_id: MessageId,
    pub conversation_id: ConversationId,
    pub session_id: SessionId,
    pub owner_instance_id: AgentInstanceId,
    pub owner_display_name: String,
    pub provider_id: ProviderId,
    pub sequence: i64,
    pub role: ConversationRole,
    pub source_timestamp: Option<i64>,
    pub captured_at: i64,
    pub revision: i64,
    pub body: String,
    pub completion: MessageCompletionState,
}

impl ContextStore {
    pub fn list_authorized_conversations(
        &self,
        filter: ConversationListFilter,
    ) -> Result<Vec<AuthorizedConversationSummary>, ContextError> {
        if filter.limit == 0 || filter.limit > MAX_CONVERSATION_PAGE_SIZE {
            return Err(ContextError::invalid("conversation list limit invalid"));
        }
        let reader = load_reader_scope(self, &filter.requesting_instance_id)?;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT c.conversation_id,c.session_id,s.instance_id,a.display_name,c.provider_id,
                 c.thread_id,c.sharing_scope,c.started_ms,c.last_activity_ms,
                 (SELECT COUNT(*) FROM conversation_message m WHERE m.conversation_id=c.conversation_id AND m.deleted_ms IS NULL)
                 FROM conversation c
                 JOIN runtime_session s ON s.session_id=c.session_id
                 JOIN agent_instance i ON i.instance_id=s.instance_id
                 JOIN agent_registry a ON a.agent_id=i.agent_id
                 WHERE c.workspace_id=?1 AND c.deleted_ms IS NULL
                 ORDER BY c.last_activity_ms DESC,c.conversation_id DESC",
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
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, i64>(9)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut matched = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
            let scope = ConversationSharingScope::parse(&r.6)?;
            if !can_read_conversation_scope(
                &r.2,
                filter.requesting_instance_id.as_str(),
                scope,
                r.5.as_deref(),
                &reader.0,
                reader.1.as_deref(),
            ) {
                continue;
            }
            if !matches_conv_filter(&filter, &r.4, &r.2, r.5.as_deref(), r.8) {
                continue;
            }
            matched.push(AuthorizedConversationSummary {
                conversation_id: ConversationId::parse(r.0)?,
                session_id: SessionId::parse(r.1)?,
                owner_instance_id: AgentInstanceId::parse(r.2)?,
                owner_display_name: r.3,
                provider_id: ProviderId::parse(r.4)?,
                thread_id: r.5.map(ThreadId::parse).transpose()?,
                sharing_scope: scope,
                started_at: r.7,
                last_activity_at: r.8,
                message_count: usize::try_from(r.9.max(0)).unwrap_or(0),
            });
        }
        Ok(matched
            .into_iter()
            .skip(filter.offset)
            .take(filter.limit)
            .collect())
    }

    pub fn get_latest_conversation(
        &self,
        filter: ConversationListFilter,
    ) -> Result<Option<AuthorizedConversationSummary>, ContextError> {
        let mut one = filter;
        one.limit = 1;
        one.offset = 0;
        Ok(self.list_authorized_conversations(one)?.into_iter().next())
    }
}

pub(super) fn load_reader_scope(
    store: &ContextStore,
    requesting_instance_id: &AgentInstanceId,
) -> Result<(String, Option<String>), ContextError> {
    let row: Option<(String, Option<String>)> = store
        .conn
        .query_row(
            "SELECT permission_scope_json,current_thread_id FROM agent_instance
             WHERE workspace_id=?1 AND instance_id=?2",
            rusqlite::params![
                store.workspace_id().as_str(),
                requesting_instance_id.as_str()
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(map_sqlite_error)?;
    let Some((perm_json, thread_id)) = row else {
        return Err(ContextError::denied("requesting agent is unavailable"));
    };
    let scope: String = serde_json::from_str(&perm_json)
        .map_err(|_| ContextError::incompatible("stored agent permission scope invalid"))?;
    Ok((scope, thread_id))
}

fn matches_conv_filter(
    f: &ConversationListFilter,
    provider: &str,
    owner: &str,
    thread: Option<&str>,
    last_activity: i64,
) -> bool {
    if f.provider_id
        .as_ref()
        .is_some_and(|p| p.as_str() != provider)
    {
        return false;
    }
    if f.owner_instance_id
        .as_ref()
        .is_some_and(|o| o.as_str() != owner)
    {
        return false;
    }
    if f.thread_id
        .as_ref()
        .is_some_and(|t| Some(t.as_str()) != thread)
    {
        return false;
    }
    if f.since_ms.is_some_and(|since| last_activity < since) {
        return false;
    }
    if f.until_ms.is_some_and(|until| last_activity > until) {
        return false;
    }
    true
}
