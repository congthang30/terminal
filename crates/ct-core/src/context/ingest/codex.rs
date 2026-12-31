use serde::{Deserialize, Serialize};

use crate::context::identity::{ConversationKey, ProviderId};
use crate::context::ingest::{
    AutoPublishConsent, IngestDecision, IngestRejectReason, Level3SupportStatus,
    VerifiedHookCandidate, build_provider_event_key, reject_to_level2, validate_candidate_body,
};

pub const CODEX_LEVEL3_STATUS: Level3SupportStatus = Level3SupportStatus::OptInGuarded;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct CodexStopHookPayload {
    pub hook_event: String,
    pub cli_version: String,
    pub session_id: String,
    pub turn_id: String,
    #[serde(default)]
    pub output_ordinal: u32,
    pub last_assistant_message: Option<String>,
    pub terminal_status: String,
    #[serde(default)]
    pub is_subagent: bool,
    #[serde(default)]
    pub continuation_active: bool,
    #[serde(default)]
    pub is_forked: bool,
    #[serde(default)]
    pub is_compacted: bool,
}

pub fn evaluate_codex_stop_hook(
    raw_json: &str,
    consent: &AutoPublishConsent,
    now_ms: i64,
) -> IngestDecision {
    let Ok(payload) = serde_json::from_str::<CodexStopHookPayload>(raw_json) else {
        return reject_to_level2(IngestRejectReason::UnknownSchema);
    };
    if payload.hook_event != "Stop" {
        return reject_to_level2(IngestRejectReason::NonTerminalOrContinuation);
    }
    if payload.is_subagent {
        return reject_to_level2(IngestRejectReason::SubagentEvent);
    }
    if payload.continuation_active {
        return reject_to_level2(IngestRejectReason::NonTerminalOrContinuation);
    }
    if payload.is_forked || payload.is_compacted {
        return reject_to_level2(IngestRejectReason::ForkOrCompactionRequiresRebind);
    }
    if payload.terminal_status != "completed" {
        return reject_to_level2(IngestRejectReason::FailureOrCancelledTurn);
    }
    if payload.turn_id.trim().is_empty() {
        return reject_to_level2(IngestRejectReason::MissingTurnIdentity);
    }
    if let Err(reason) =
        consent.validate_gate("codex", &payload.cli_version, &payload.session_id, now_ms)
    {
        return reject_to_level2(reason);
    }
    let body = match validate_candidate_body(payload.last_assistant_message.as_deref()) {
        Ok(b) => b,
        Err(reason) => return reject_to_level2(reason),
    };
    let (Ok(provider_id), Ok(conversation_key), Ok(stable_op_key)) = (
        ProviderId::parse("codex"),
        ConversationKey::parse(&payload.session_id),
        build_provider_event_key(
            "codex",
            &payload.session_id,
            &payload.turn_id,
            payload.output_ordinal,
        ),
    ) else {
        return reject_to_level2(IngestRejectReason::UnknownSchema);
    };
    IngestDecision::Accept(VerifiedHookCandidate {
        provider_id,
        conversation_key,
        turn_id: payload.turn_id,
        stable_op_key,
        body,
        kind: consent.allowed_kind,
    })
}
