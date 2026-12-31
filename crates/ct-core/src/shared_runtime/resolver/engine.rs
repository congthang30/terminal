use serde::{Deserialize, Serialize};

use crate::context::{
    AgentInstanceId, ContextError, ContextStore, ConversationId, ProviderId, ThreadId, WorkspaceId,
};
use crate::shared_runtime::conversations::{
    ConversationListFilter, ConversationSearchHit, ConversationSearchQuery, LastMessagesQuery,
    RetrievedConversationMessage,
};
use crate::shared_runtime::graph::{ContextNodeKind, ContextNodeRecord, StaleDependencyFinding};
use crate::shared_runtime::identity::AgentInstanceRecord;

use super::intent::{ParsedUserQuery, QueryIntent, TimeRangeHint, parse_user_query};

const DAY_MS: i64 = 86_400_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolveContextRequest {
    pub requesting_instance_id: AgentInstanceId,
    pub prompt: String,
    pub thread_id: Option<ThreadId>,
    pub now_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedContextCandidate {
    pub instance_id: AgentInstanceId,
    pub display_name: String,
    pub provider_id: ProviderId,
    pub conversation_id: ConversationId,
    pub last_activity_at: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ResolvedContextBundle {
    pub workspace_id: WorkspaceId,
    pub workspace_revision: i64,
    pub event_sequence: i64,
    pub parsed_query: ParsedUserQuery,
    pub resolved_target_instance: Option<AgentInstanceRecord>,
    pub ambiguity_candidates: Vec<ResolvedContextCandidate>,
    pub exact_messages: Vec<RetrievedConversationMessage>,
    pub search_hits: Vec<ConversationSearchHit>,
    pub decisions: Vec<ContextNodeRecord>,
    pub related_nodes: Vec<ContextNodeRecord>,
    pub stale_findings: Vec<StaleDependencyFinding>,
    pub missing_info: Vec<String>,
}

impl ContextStore {
    pub fn resolve_context(
        &self,
        req: ResolveContextRequest,
    ) -> Result<ResolvedContextBundle, ContextError> {
        let ws = self.workspace_state()?;
        let event_sequence = self.latest_runtime_event_sequence()?;
        let _caller = self.get_agent_instance(&req.requesting_instance_id)?;
        let parsed = parse_user_query(&req.prompt);
        let (since_ms, until_ms) = time_bounds(parsed.time_hint, req.now_ms);
        let instances = self.list_agent_instances()?;

        let target_instance = select_target_instance(&instances, &parsed);
        let convs = self.list_authorized_conversations(ConversationListFilter {
            requesting_instance_id: req.requesting_instance_id.clone(),
            provider_id: parsed.referenced_provider.clone(),
            owner_instance_id: target_instance.as_ref().map(|i| i.instance_id.clone()),
            thread_id: req.thread_id.clone(),
            since_ms,
            until_ms,
            limit: 10,
            offset: 0,
        })?;

        let mut ambiguity_candidates = Vec::new();
        if parsed.referenced_provider.is_some()
            && parsed.referenced_instance_label.is_none()
            && distinct_owners(&convs) > 1
        {
            for c in &convs {
                ambiguity_candidates.push(ResolvedContextCandidate {
                    instance_id: c.owner_instance_id.clone(),
                    display_name: c.owner_display_name.clone(),
                    provider_id: c.provider_id.clone(),
                    conversation_id: c.conversation_id.clone(),
                    last_activity_at: c.last_activity_at,
                });
            }
        }

        let mut exact_messages = Vec::new();
        let mut missing_info = Vec::new();
        let needs_messages = matches!(
            parsed.intent,
            QueryIntent::ExactConversationQuote
                | QueryIntent::LatestMessages
                | QueryIntent::ContinueWork
                | QueryIntent::ImplementFromAnalysis
                | QueryIntent::ReviewChanges
                | QueryIntent::CompareApproaches
        );
        if needs_messages {
            if let Some(latest_conv) = convs.first() {
                exact_messages = self.get_last_n_messages(LastMessagesQuery {
                    requesting_instance_id: req.requesting_instance_id.clone(),
                    conversation_id: Some(latest_conv.conversation_id.clone()),
                    provider_id: parsed.referenced_provider.clone(),
                    owner_instance_id: target_instance.as_ref().map(|i| i.instance_id.clone()),
                    thread_id: req.thread_id.clone(),
                    role: parsed.requested_role,
                    completed_only: true,
                    limit: parsed.requested_message_limit.clamp(1, 50),
                })?;
                // If user asked for a specific role (e.g. User) and we also want surrounding context, keep exact role.
                // If role was specified and empty, fallback to non-role-filtered final messages so user sees what exists.
                if exact_messages.is_empty() && parsed.requested_role.is_some() {
                    exact_messages = self.get_last_n_messages(LastMessagesQuery {
                        requesting_instance_id: req.requesting_instance_id.clone(),
                        conversation_id: Some(latest_conv.conversation_id.clone()),
                        provider_id: None,
                        owner_instance_id: None,
                        thread_id: None,
                        role: None,
                        completed_only: true,
                        limit: 4,
                    })?;
                }
            } else {
                missing_info.push("No authorized matching conversation found.".into());
            }
        }

        let mut search_hits = Vec::new();
        if !parsed.search_keywords.is_empty() {
            let search_text = parsed.search_keywords.join(" ");
            if let Ok(hits) = self.search_conversation_messages(ConversationSearchQuery {
                requesting_instance_id: req.requesting_instance_id.clone(),
                query: search_text,
                exact_phrase: false,
                provider_id: parsed.referenced_provider.clone(),
                owner_instance_id: target_instance.as_ref().map(|i| i.instance_id.clone()),
                thread_id: req.thread_id.clone(),
                role: None,
                since_ms,
                until_ms,
                limit: 8,
            }) {
                search_hits = hits;
            }
        }

        let decisions = self.list_authorized_nodes_by_kind(
            ContextNodeKind::Decision,
            &req.requesting_instance_id,
            req.thread_id.as_ref(),
            10,
        )?;
        let mut related_nodes = self.list_authorized_nodes_by_kind(
            ContextNodeKind::Requirement,
            &req.requesting_instance_id,
            req.thread_id.as_ref(),
            10,
        )?;
        let mut analyses = self.list_authorized_nodes_by_kind(
            ContextNodeKind::Analysis,
            &req.requesting_instance_id,
            req.thread_id.as_ref(),
            6,
        )?;
        related_nodes.append(&mut analyses);

        let mut stale_findings = Vec::new();
        for node in related_nodes.iter().take(4) {
            if let Ok(mut found) =
                self.detect_stale_dependencies(&node.node_id, &req.requesting_instance_id)
            {
                stale_findings.append(&mut found);
            }
        }

        if exact_messages.is_empty() && search_hits.is_empty() && decisions.is_empty() {
            missing_info.push("No authorized conversation excerpts or decisions matched.".into());
        }

        Ok(ResolvedContextBundle {
            workspace_id: ws.id,
            workspace_revision: ws.current_revision,
            event_sequence,
            parsed_query: parsed,
            resolved_target_instance: target_instance,
            ambiguity_candidates,
            exact_messages,
            search_hits,
            decisions,
            related_nodes,
            stale_findings,
            missing_info,
        })
    }
}

fn select_target_instance(
    instances: &[AgentInstanceRecord],
    parsed: &ParsedUserQuery,
) -> Option<AgentInstanceRecord> {
    if let Some(ref label) = parsed.referenced_instance_label {
        let lower = label.to_ascii_lowercase();
        if let Some(found) = instances
            .iter()
            .find(|i| i.display_name.to_ascii_lowercase() == lower)
        {
            return Some(found.clone());
        }
    }
    if let Some(ref prov) = parsed.referenced_provider {
        let matches: Vec<&AgentInstanceRecord> = instances
            .iter()
            .filter(|i| &i.provider_id == prov)
            .collect();
        if matches.len() == 1 {
            return Some(matches[0].clone());
        }
    }
    None
}

fn distinct_owners(
    convs: &[crate::shared_runtime::conversations::AuthorizedConversationSummary],
) -> usize {
    let mut owners = std::collections::HashSet::new();
    for c in convs {
        owners.insert(c.owner_instance_id.as_str());
    }
    owners.len()
}

fn time_bounds(hint: TimeRangeHint, now_ms: i64) -> (Option<i64>, Option<i64>) {
    match hint {
        TimeRangeHint::Today => (Some(now_ms.saturating_sub(DAY_MS)), None),
        TimeRangeHint::Yesterday => (
            Some(now_ms.saturating_sub(DAY_MS * 2)),
            Some(now_ms.saturating_sub(DAY_MS / 2)),
        ),
        TimeRangeHint::Latest | TimeRangeHint::All => (None, None),
    }
}
