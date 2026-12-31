use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::context::identity::{
    AgentInstanceId, AppRunId, ConnectionId, ConversationKey, GrantId, PaneGeneration, ProviderId,
    ThreadId, WorkspaceId, encode_hex,
};
use crate::context::policy::GrantScope;

pub const BOOTSTRAP_NONCE_TTL_MS: i64 = 60 * 1000;
pub const MANUAL_PAIR_WINDOW_TTL_MS: i64 = 120 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionVerificationLevel {
    Unknown,
    ProcessVerified,
    ConnectionVerified,
    PaneVerified,
    ConversationVerified,
    SingleDocApproved,
}

impl ConnectionVerificationLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown (unverified)",
            Self::ProcessVerified => "Process verified",
            Self::ConnectionVerified => "Connection verified",
            Self::PaneVerified => "Pane verified",
            Self::ConversationVerified => "Conversation verified",
            Self::SingleDocApproved => "Single-doc approved",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    Disconnected,
    Connecting,
    AwaitingPairing,
    PendingApproval,
    Connected,
    Restricted,
    Authorized,
    Expired,
    Revoked,
    Error,
    Unsupported,
}

impl ConnectionStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Disconnected => "Disconnected",
            Self::Connecting => "Connecting",
            Self::AwaitingPairing => "Awaiting Pairing",
            Self::PendingApproval => "Pending Approval",
            Self::Connected => "Connected",
            Self::Restricted => "Restricted (1-Doc)",
            Self::Authorized => "Authorized",
            Self::Expired => "Expired",
            Self::Revoked => "Revoked",
            Self::Error => "Error",
            Self::Unsupported => "Unsupported",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootstrapGrantPayload {
    pub workspace_id: WorkspaceId,
    pub db_path: PathBuf,
    pub thread_id: ThreadId,
    pub grant_id: GrantId,
    pub principal: String,
    pub author_label: String,
    pub provider: Option<ProviderId>,
    pub connection_id: ConnectionId,
    pub conversation_key: Option<ConversationKey>,
    pub pane_generation: PaneGeneration,
}

#[derive(Debug, Clone)]
pub struct IssueBootstrapInput {
    pub app_run_id: AppRunId,
    pub ancestor_pid: u32,
    pub payload: BootstrapGrantPayload,
}

#[derive(Debug, Clone)]
pub struct IssuedBootstrap {
    pub launch_id: String,
    pub nonce_hex: String,
    pub expires_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualPairFingerprint {
    pub pair_id: String,
    pub connection_id: ConnectionId,
    pub fingerprint: String,
    pub expires_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingPairSummary {
    pub pair_id: String,
    pub connection_id: ConnectionId,
    pub fingerprint: String,
    pub peer_pid: u32,
    pub provider_hint: Option<String>,
    pub matched_pane_id: Option<String>,
    pub verification_level: ConnectionVerificationLevel,
    pub expires_ms: i64,
    pub confirmed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveConnectionRecord {
    pub connection_id: ConnectionId,
    pub grant_id: Option<GrantId>,
    pub principal: String,
    pub author_label: String,
    pub provider: Option<ProviderId>,
    pub workspace_id: WorkspaceId,
    pub thread_id: ThreadId,
    pub pane_id: Option<String>,
    pub pane_generation: Option<PaneGeneration>,
    pub peer_pid: u32,
    pub verification_level: ConnectionVerificationLevel,
    pub status: ConnectionStatus,
    pub expires_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneGrantOwnership {
    pub workspace_id: WorkspaceId,
    pub db_path: PathBuf,
    pub grant_id: GrantId,
    pub connection_id: ConnectionId,
    pub pane_generation: PaneGeneration,
}

#[derive(Debug, Clone)]
pub struct ManagedPaneLaunch {
    pub pane_id: String,
    pub pane_generation: PaneGeneration,
    pub shell_pid: u32,
    pub shell_start_time: Option<u64>,
    pub provider: Option<ProviderId>,
    pub is_isolated_server: bool,
    pub payload: Option<BootstrapGrantPayload>,
    pub verification_level: ConnectionVerificationLevel,
    pub is_restricted: bool,
    pub grant_expires_ms: i64,
    pub claimed_pid: Option<u32>,
    pub claimed_start_time: Option<u64>,
    pub revoked: bool,
}

#[derive(Debug, Clone)]
pub struct TypedLaunchRecord {
    pub app_run_id: AppRunId,
    pub workspace_id: WorkspaceId,
    pub thread_id: ThreadId,
    pub instance_id: AgentInstanceId,
    pub pane_generation: PaneGeneration,
    pub executable_path: PathBuf,
    pub scope: GrantScope,
}

pub fn format_fingerprint_128(bytes: &[u8; 16]) -> String {
    let hex = encode_hex(bytes).to_ascii_uppercase();
    format!(
        "{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..16],
        &hex[16..24],
        &hex[24..32]
    )
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
