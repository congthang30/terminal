use serde::{Deserialize, Serialize};

use crate::context::{
    AgentInstanceId, ConversationId, MessageId, ProviderId, SessionId, ThreadId, WorkspaceId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationSharingScope {
    Private,
    TaskShared,
    ThreadShared,
    WorkspaceShared,
    FullConversationShared,
}

impl ConversationSharingScope {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::TaskShared => "task_shared",
            Self::ThreadShared => "thread_shared",
            Self::WorkspaceShared => "workspace_shared",
            Self::FullConversationShared => "full_conversation_shared",
        }
    }

    pub(super) fn parse(raw: &str) -> Result<Self, crate::context::ContextError> {
        match raw {
            "private" => Ok(Self::Private),
            "task_shared" => Ok(Self::TaskShared),
            "thread_shared" => Ok(Self::ThreadShared),
            "workspace_shared" => Ok(Self::WorkspaceShared),
            "full_conversation_shared" => Ok(Self::FullConversationShared),
            _ => Err(crate::context::ContextError::incompatible(
                "stored conversation scope invalid",
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConversationRole {
    User,
    Assistant,
    ToolSummary,
}

impl ConversationRole {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::ToolSummary => "tool_summary",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageCompletionState {
    Partial,
    Final,
    Interrupted,
    Edited,
    Superseded,
}

impl MessageCompletionState {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Partial => "partial",
            Self::Final => "final",
            Self::Interrupted => "interrupted",
            Self::Edited => "edited",
            Self::Superseded => "superseded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureMethod {
    NativeHook,
    SessionFile,
    StructuredStream,
    McpManual,
    SharedFile,
    TerminalFallback,
    UserEntry,
}

impl CaptureMethod {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::NativeHook => "native_hook",
            Self::SessionFile => "session_file",
            Self::StructuredStream => "structured_stream",
            Self::McpManual => "mcp_manual",
            Self::SharedFile => "shared_file",
            Self::TerminalFallback => "terminal_fallback",
            Self::UserEntry => "user_entry",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaptureConfidence {
    Verified,
    High,
    Ambiguous,
    Low,
    Unknown,
}

impl CaptureConfidence {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::High => "high",
            Self::Ambiguous => "ambiguous",
            Self::Low => "low",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateConversationInput {
    pub conversation_id: ConversationId,
    pub session_id: SessionId,
    pub provider_conversation_id: Option<String>,
    pub thread_id: Option<ThreadId>,
    pub sharing_scope: ConversationSharingScope,
    pub started_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationRecord {
    pub conversation_id: ConversationId,
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    pub provider_id: ProviderId,
    pub provider_conversation_id: Option<String>,
    pub thread_id: Option<ThreadId>,
    pub sharing_scope: ConversationSharingScope,
    pub started_at: i64,
    pub last_activity_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureMessageInput {
    pub message_id: MessageId,
    pub conversation_id: ConversationId,
    pub role: ConversationRole,
    pub source_timestamp: Option<i64>,
    pub source_event_id: String,
    pub body: String,
    pub completion: MessageCompletionState,
    pub capture_method: CaptureMethod,
    pub confidence: CaptureConfidence,
    pub captured_at: i64,
    pub agent_instance_id: Option<AgentInstanceId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedMessageRecord {
    pub message_id: MessageId,
    pub conversation_id: ConversationId,
    pub session_id: SessionId,
    pub sequence: i64,
    pub role: ConversationRole,
    pub revision: i64,
    pub body: String,
    pub completion: MessageCompletionState,
    pub capture_method: CaptureMethod,
    pub confidence: CaptureConfidence,
    pub source_event_id: String,
    pub captured_at: i64,
    pub was_duplicate: bool,
}
