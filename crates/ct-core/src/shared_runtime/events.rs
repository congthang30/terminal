use serde::{Deserialize, Serialize};

use crate::context::{EventId, SessionId, WorkspaceId};
use crate::shared_runtime::conversations::ConversationSharingScope;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventVisibility {
    Private,
    TaskShared,
    ThreadShared,
    WorkspaceShared,
    FullConversationShared,
}

impl EventVisibility {
    pub(crate) fn as_str(&self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::TaskShared => "task_shared",
            Self::ThreadShared => "thread_shared",
            Self::WorkspaceShared => "workspace_shared",
            Self::FullConversationShared => "full_conversation_shared",
        }
    }

    pub(crate) fn from_conversation_scope(scope: ConversationSharingScope) -> Self {
        match scope {
            ConversationSharingScope::Private => Self::Private,
            ConversationSharingScope::TaskShared => Self::TaskShared,
            ConversationSharingScope::ThreadShared => Self::ThreadShared,
            ConversationSharingScope::WorkspaceShared => Self::WorkspaceShared,
            ConversationSharingScope::FullConversationShared => Self::FullConversationShared,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppendRuntimeEvent {
    pub aggregate_id: String,
    pub aggregate_revision: i64,
    pub actor_id: Option<String>,
    pub session_id: Option<SessionId>,
    pub event_type: String,
    pub schema_version: i64,
    pub occurred_at: i64,
    pub correlation_id: Option<String>,
    pub causation_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub payload_json: String,
    pub visibility: EventVisibility,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeEventRecord {
    pub event_id: EventId,
    pub workspace_id: WorkspaceId,
    pub sequence: i64,
    pub aggregate_id: String,
    pub aggregate_revision: i64,
    pub actor_id: Option<String>,
    pub session_id: Option<SessionId>,
    pub event_type: String,
    pub schema_version: i64,
    pub occurred_at: i64,
    pub correlation_id: Option<String>,
    pub causation_id: Option<String>,
    pub idempotency_key: Option<String>,
    pub payload_json: String,
    pub visibility: EventVisibility,
}
