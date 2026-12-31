use serde::{Deserialize, Serialize};

use crate::context::error::map_sqlite_error;
use crate::context::search_norm::{build_fts5_query, fold_vietnamese_search};
use crate::context::{
    AgentInstanceId, ContextError, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    ThreadId,
};

use super::decode::{parse_completion, parse_role};
use super::retrieval::can_read_conversation_scope;
use super::retrieval_query::{RetrievedConversationMessage, load_reader_scope};
use super::retrieval_types::MAX_CONVERSATION_PAGE_SIZE;
use super::types::{ConversationRole, ConversationSharingScope};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationSearchQuery {
    pub requesting_instance_id: AgentInstanceId,
    pub query: String,
    pub exact_phrase: bool,
    pub provider_id: Option<ProviderId>,
    pub owner_instance_id: Option<AgentInstanceId>,
    pub thread_id: Option<ThreadId>,
    pub role: Option<ConversationRole>,
    pub since_ms: Option<i64>,
    pub until_ms: Option<i64>,
    pub limit: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationSearchHit {
    pub message: RetrievedConversationMessage,
    pub score: f64,
    pub snippet: String,
}

impl ContextStore {
    pub fn search_conversation_messages(
        &self,
        query: ConversationSearchQuery,
    ) -> Result<Vec<ConversationSearchHit>, ContextError> {
        let trimmed = query.query.trim();
        if trimmed.is_empty() || query.limit == 0 || query.limit > MAX_CONVERSATION_PAGE_SIZE {
            return Err(ContextError::invalid("conversation search query invalid"));
        }
        let reader = load_reader_scope(self, &query.requesting_instance_id)?;
        let Some(fts_expr) = build_fts5_query(trimmed) else {
            return Ok(Vec::new());
        };
        let exact_folded = if query.exact_phrase {
            Some(fold_vietnamese_search(trimmed))
        } else {
            None
        };
        let fetch_limit = (query.limit.saturating_mul(6)).clamp(20, 400) as i64;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT m.message_id,m.conversation_id,m.session_id,s.instance_id,a.display_name,
                 c.provider_id,c.sharing_scope,c.thread_id,m.sequence_no,m.role,
                 m.source_timestamp_ms,r.captured_ms,m.current_revision,r.body,r.completion_state,
                 bm25(conversation_message_fts)
                 FROM conversation_message_fts f
                 JOIN conversation_message m ON m.message_id=f.message_id
                 JOIN conversation c ON c.conversation_id=m.conversation_id
                 JOIN runtime_session s ON s.session_id=c.session_id
                 JOIN agent_instance i ON i.instance_id=s.instance_id
                 JOIN agent_registry a ON a.agent_id=i.agent_id
                 JOIN message_revision r ON r.message_id=m.message_id AND r.revision_no=m.current_revision
                 WHERE f.workspace_id=?1 AND conversation_message_fts MATCH ?2
                   AND c.deleted_ms IS NULL AND m.deleted_ms IS NULL
                 ORDER BY bm25(conversation_message_fts) ASC, r.captured_ms DESC
                 LIMIT ?3",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(
                rusqlite::params![self.workspace_id().as_str(), fts_expr, fetch_limit],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, i64>(8)?,
                        row.get::<_, String>(9)?,
                        row.get::<_, Option<i64>>(10)?,
                        row.get::<_, i64>(11)?,
                        row.get::<_, i64>(12)?,
                        row.get::<_, String>(13)?,
                        row.get::<_, String>(14)?,
                        row.get::<_, f64>(15)?,
                    ))
                },
            )
            .map_err(map_sqlite_error)?;
        let mut hits = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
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
            if !matches_search_filters(&query, &r.5, &r.3, r.7.as_deref(), role, r.11) {
                continue;
            }
            if let Some(ref phrase) = exact_folded
                && !fold_vietnamese_search(&r.13).contains(phrase)
            {
                continue;
            }
            let snippet = build_snippet(&r.13, 180);
            hits.push(ConversationSearchHit {
                message: RetrievedConversationMessage {
                    message_id: MessageId::parse(r.0)?,
                    conversation_id: ConversationId::parse(r.1)?,
                    session_id: SessionId::parse(r.2)?,
                    owner_instance_id: AgentInstanceId::parse(r.3)?,
                    owner_display_name: r.4,
                    provider_id: ProviderId::parse(r.5)?,
                    sequence: r.8,
                    role,
                    source_timestamp: r.10,
                    captured_at: r.11,
                    revision: r.12,
                    body: r.13,
                    completion: parse_completion(&r.14)?,
                },
                score: -r.15,
                snippet,
            });
            if hits.len() >= query.limit {
                break;
            }
        }
        Ok(hits)
    }
}

fn matches_search_filters(
    q: &ConversationSearchQuery,
    provider: &str,
    owner: &str,
    thread: Option<&str>,
    role: ConversationRole,
    captured_ms: i64,
) -> bool {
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
    if q.since_ms.is_some_and(|s| captured_ms < s) {
        return false;
    }
    if q.until_ms.is_some_and(|u| captured_ms > u) {
        return false;
    }
    true
}

fn build_snippet(body: &str, max_chars: usize) -> String {
    let trimmed = body.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    out.push('…');
    out
}
