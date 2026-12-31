use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use thiserror::Error;

pub const MAX_SAFE_INT: u64 = 9_007_199_254_740_991;
pub const MAX_BODY_BYTES: usize = 32_768;
pub const MAX_PUBLISH_ARGS_BYTES: usize = 40_960;
pub const DEFAULT_READ_BYTES: usize = 4_096;
pub const MIN_READ_BYTES: usize = 128;
pub const MAX_READ_BYTES: usize = 8_192;
pub const MAX_DETAILS_BYTES: usize = 4_096;
pub const DEFAULT_SEARCH_LIMIT: usize = 5;
pub const MAX_SEARCH_LIMIT: usize = 20;
pub const DUPLICATE_WINDOW_MS: u64 = 300_000;
pub const CURSOR_TTL_MS: u64 = 300_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpikeClock {
    Fake(u64),
    System,
}

impl SpikeClock {
    pub fn now_ms(&self) -> u64 {
        match self {
            Self::Fake(ts) => *ts,
            Self::System => std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        }
    }

    pub fn advance_ms(&mut self, delta: u64) {
        if let Self::Fake(ts) = self {
            *ts = ts.saturating_add(delta);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContextKind {
    Requirement,
    Analysis,
    Implementation,
    Review,
    Fix,
    Test,
    Decision,
}

impl ContextKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Requirement => "requirement",
            Self::Analysis => "analysis",
            Self::Implementation => "implementation",
            Self::Review => "review",
            Self::Fix => "fix",
            Self::Test => "test",
            Self::Decision => "decision",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntrySource {
    Manual,
    Tool,
    Hook,
    Snapshot,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Lifecycle {
    Effective,
    Superseded,
    Deleted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Freshness {
    Valid,
    Potential,
    Stale,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerificationStatus {
    Reported,
    Observed,
    Snapshot,
    Human,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ContextRef {
    pub id: String,
    pub version: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeAction {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileChange {
    pub file: String,
    pub action: ChangeAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestSummary {
    pub passed: u32,
    pub failed: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EntryDetails {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<FileChange>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tests: Option<TestSummary>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_issues: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next_steps: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntryMeta {
    #[serde(rename = "ref")]
    pub reference: ContextRef,
    pub kind: ContextKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    pub author: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub provider: Option<String>,
    pub source: EntrySource,
    pub created_revision: u64,
    pub created_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub estimated_tokens: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_refs: Option<Vec<ContextRef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<ContextRef>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub related_files: Option<Vec<String>>,
    pub verification_status: VerificationStatus,
    pub freshness: Freshness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Resolution {
    Unique,
    Ambiguous,
    Empty,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    Unbound,
    Denied,
    NotFound,
    Gone,
    ConsentRequired,
    SecretBlocked,
    Invalid,
    TooLarge,
    Quota,
    Busy,
    UnknownOutcome,
    Conflict,
    PossibleDuplicate,
    StaleCursor,
    StaleVersion,
    Incompatible,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Error)]
#[error("{code:?} (retryable={retryable})")]
pub struct ContractError {
    pub code: ErrorCode,
    pub retryable: bool,
}

impl ContractError {
    pub fn fatal(code: ErrorCode) -> Self {
        Self {
            code,
            retryable: false,
        }
    }

    pub fn retryable(code: ErrorCode) -> Self {
        Self {
            code,
            retryable: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofLevel {
    ExactConversation,
    SingleDocUnverified,
    Ambiguous,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct ConnectionGrant {
    pub binding_id: String,
    pub workspace_id: String,
    pub thread_id: String,
    pub principal: String,
    pub author_label: String,
    pub provider: Option<String>,
    pub instance_id: String,
    pub pane_generation: u64,
    pub connection_id: String,
    pub conversation_key: Option<String>,
    pub proof_level: ProofLevel,
    pub binding_epoch: u64,
    pub policy_epoch: u64,
    pub can_read_list: bool,
    pub can_read_metadata: bool,
    pub can_read_body: bool,
    pub can_supersede_any: bool,
    pub writable_kinds: BTreeSet<ContextKind>,
    pub single_doc_ref: Option<ContextRef>,
    pub single_doc_consumed: bool,
    pub expires_ms: u64,
    pub revoked: bool,
}

impl ConnectionGrant {
    pub fn is_active(&self, now_ms: u64, workspace_policy_epoch: u64) -> bool {
        !self.revoked && now_ms <= self.expires_ms && self.policy_epoch == workspace_policy_epoch
    }
}
