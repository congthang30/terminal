use serde::{Deserialize, Serialize};

use crate::context::{AgentInstanceId, ProviderId, SessionId, ThreadId, WorkspaceId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NativeIdentityStatus {
    Unverified,
    Verified,
    Rejected,
}

impl NativeIdentityStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unverified => "unverified",
            Self::Verified => "verified",
            Self::Rejected => "rejected",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartSessionInput {
    pub session_id: SessionId,
    pub instance_id: AgentInstanceId,
    pub provider_session_id: Option<String>,
    pub terminal_id: String,
    pub parent_session_id: Option<SessionId>,
    pub current_thread_id: Option<ThreadId>,
    pub identity_status: NativeIdentityStatus,
    pub started_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumeSessionInput {
    pub provider_id: ProviderId,
    pub instance_id: AgentInstanceId,
    pub provider_session_id: String,
    pub terminal_id: String,
    pub resumed_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSessionRecord {
    pub workspace_id: WorkspaceId,
    pub session_id: SessionId,
    pub instance_id: AgentInstanceId,
    pub provider_id: ProviderId,
    pub provider_session_id: Option<String>,
    pub terminal_id: String,
    pub parent_session_id: Option<SessionId>,
    pub current_thread_id: Option<ThreadId>,
    pub identity_status: NativeIdentityStatus,
    pub started_at: i64,
    pub last_seen_at: i64,
    pub ended_at: Option<i64>,
}
