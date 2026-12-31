pub mod agy;
pub mod claude;
pub mod codex;
pub mod gemini;

use serde::{Deserialize, Serialize};

use crate::context::digest::OperationIdentity;
use crate::context::entry::{EntryKind, PublishReceipt};
use crate::context::error::ContextError;
use crate::context::identity::{ConversationKey, OperationKey, ProviderId, ThreadId, WorkspaceId};
use crate::context::policy::Actor;
use crate::context::safety::check_no_secrets;
use crate::context::store::ContextStore;
use crate::context::store_publish::PublishInput;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareLevel {
    Level1Manual,
    Level2ExplicitTool,
    Level3AssistedAuto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level3SupportStatus {
    OptInGuarded,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoPublishConsent {
    pub enabled: bool,
    pub kill_switch_active: bool,
    pub provider_id: String,
    pub allowed_versions: Vec<String>,
    pub workspace_id: WorkspaceId,
    pub thread_id: ThreadId,
    pub expected_conversation: ConversationKey,
    pub allowed_kind: EntryKind,
    pub expires_ms: i64,
}

impl AutoPublishConsent {
    pub fn validate_gate(
        &self,
        provider_id: &str,
        provider_version: &str,
        conversation_id: &str,
        now_ms: i64,
    ) -> Result<(), IngestRejectReason> {
        if !self.enabled {
            return Err(IngestRejectReason::ConsentDisabled);
        }
        if self.kill_switch_active {
            return Err(IngestRejectReason::KillSwitchActive);
        }
        if self.expires_ms <= now_ms {
            return Err(IngestRejectReason::ConsentExpired);
        }
        if self.provider_id != provider_id {
            return Err(IngestRejectReason::ProviderMismatch);
        }
        if !self.allowed_versions.iter().any(|v| v == provider_version) {
            return Err(IngestRejectReason::VersionNotAllowlisted);
        }
        if self.expected_conversation.as_str() != conversation_id {
            return Err(IngestRejectReason::ConversationMismatch);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IngestRejectReason {
    UnsupportedProviderLevel3,
    ConsentDisabled,
    KillSwitchActive,
    ConsentExpired,
    ProviderMismatch,
    VersionNotAllowlisted,
    ConversationMismatch,
    MissingTurnIdentity,
    EmptyOrNullFinalText,
    NonTerminalOrContinuation,
    SubagentEvent,
    FailureOrCancelledTurn,
    ForkOrCompactionRequiresRebind,
    SecretBlocked,
    UnknownSchema,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedHookCandidate {
    pub provider_id: ProviderId,
    pub conversation_key: ConversationKey,
    pub turn_id: String,
    pub stable_op_key: OperationKey,
    pub body: String,
    pub kind: EntryKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IngestDecision {
    Accept(VerifiedHookCandidate),
    Reject {
        reason: IngestRejectReason,
        fallback: ShareLevel,
    },
}

pub fn reject_to_level2(reason: IngestRejectReason) -> IngestDecision {
    IngestDecision::Reject {
        reason,
        fallback: ShareLevel::Level2ExplicitTool,
    }
}

pub fn build_provider_event_key(
    provider: &str,
    conv: &str,
    turn: &str,
    ordinal: u32,
) -> Result<OperationKey, ContextError> {
    let raw = format!("{provider}_{conv}_{turn}_{ordinal}");
    let sanitized: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    OperationKey::parse(sanitized)
}

pub fn validate_candidate_body(text: Option<&str>) -> Result<String, IngestRejectReason> {
    let Some(raw) = text else {
        return Err(IngestRejectReason::EmptyOrNullFinalText);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(IngestRejectReason::EmptyOrNullFinalText);
    }
    if check_no_secrets(trimmed).is_err() {
        return Err(IngestRejectReason::SecretBlocked);
    }
    Ok(trimmed.to_string())
}

pub fn commit_hook_candidate(
    store: &mut ContextStore,
    actor: &Actor,
    thread_id: &ThreadId,
    candidate: VerifiedHookCandidate,
) -> Result<PublishReceipt, ContextError> {
    let op = OperationIdentity::provider_event(candidate.stable_op_key);
    store.publish(
        actor,
        &op,
        PublishInput {
            thread_id: thread_id.clone(),
            kind: candidate.kind,
            body: candidate.body,
            title: Some(format!(
                "Auto-shared {} final",
                candidate.provider_id.as_str()
            )),
            summary: None,
            tags: vec!["auto-publish".into()],
            task_id: None,
            parents: Vec::new(),
            supersedes: None,
            details: None,
            source_turn: Some(candidate.turn_id),
            audience_principals: None,
            verification_status: None,
            allow_duplicate_intent: false,
        },
    )
}
