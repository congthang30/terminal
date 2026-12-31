use serde::{Deserialize, Serialize};

use crate::context::{AgentId, AgentInstanceId, ProviderId, ThreadId, WorkspaceId};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentCapability {
    CaptureUserMessage,
    CaptureAssistantFinal,
    NativeSessionIdentity,
    TurnCompletion,
    ContextInjection,
    StructuredEvents,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentPermissionScope {
    Private,
    TaskShared,
    ThreadShared,
    WorkspaceShared,
    FullConversationShared,
}

impl AgentPermissionScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::TaskShared => "task_shared",
            Self::ThreadShared => "thread_shared",
            Self::WorkspaceShared => "workspace_shared",
            Self::FullConversationShared => "full_conversation_shared",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentRuntimeStatus {
    Starting,
    Active,
    Idle,
    Disconnected,
    Failed,
}

impl AgentRuntimeStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Active => "active",
            Self::Idle => "idle",
            Self::Disconnected => "disconnected",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterAgentInstance {
    pub agent_id: AgentId,
    pub instance_id: AgentInstanceId,
    pub provider_id: ProviderId,
    pub display_name: String,
    pub terminal_id: String,
    pub capabilities: Vec<AgentCapability>,
    pub permission_scope: AgentPermissionScope,
    pub runtime_status: AgentRuntimeStatus,
    pub now_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentInstanceRecord {
    pub workspace_id: WorkspaceId,
    pub agent_id: AgentId,
    pub instance_id: AgentInstanceId,
    pub provider_id: ProviderId,
    pub display_name: String,
    pub terminal_id: String,
    pub capabilities: Vec<AgentCapability>,
    pub permission_scope: AgentPermissionScope,
    pub current_thread_id: Option<ThreadId>,
    pub current_task_id: Option<String>,
    pub runtime_status: AgentRuntimeStatus,
    pub last_seen_at: i64,
    pub last_delivered_revision: i64,
    pub last_acknowledged_revision: i64,
}
