use serde::{Deserialize, Serialize};

use crate::context::identity::{ConversationKey, ProviderId};
use crate::context::ingest::{
    AutoPublishConsent, IngestDecision, IngestRejectReason, Level3SupportStatus,
    VerifiedHookCandidate, build_provider_event_key, reject_to_level2, validate_candidate_body,
};

pub const CLAUDE_LEVEL3_STATUS: Level3SupportStatus = Level3SupportStatus::OptInGuarded;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ClaudeStopHookPayload {
    pub hook_event_name: String,
    pub cli_version: String,
    pub session_id: String,
    pub turn_id: String,
    #[serde(default)]
    pub output_ordinal: u32,
    pub last_assistant_message: Option<String>,
    #[serde(default)]
    pub stop_hook_active: bool,
    #[serde(default)]
    pub is_retry: bool,
    #[serde(default)]
    pub is_forked: bool,
    #[serde(default)]
    pub is_streaming_delta: bool,
}

pub fn evaluate_claude_stop_hook(
    raw_json: &str,
    consent: &AutoPublishConsent,
    now_ms: i64,
) -> IngestDecision {
    let Ok(payload) = serde_json::from_str::<ClaudeStopHookPayload>(raw_json) else {
        return reject_to_level2(IngestRejectReason::UnknownSchema);
    };
    match payload.hook_event_name.as_str() {
        "Stop" => {}
        "SubagentStop" => return reject_to_level2(IngestRejectReason::SubagentEvent),
        "StopFailure" | "Interrupt" => {
            return reject_to_level2(IngestRejectReason::FailureOrCancelledTurn);
        }
        _ => return reject_to_level2(IngestRejectReason::NonTerminalOrContinuation),
    }
    if payload.stop_hook_active || payload.is_retry || payload.is_streaming_delta {
        return reject_to_level2(IngestRejectReason::NonTerminalOrContinuation);
    }
    if payload.is_forked {
        return reject_to_level2(IngestRejectReason::ForkOrCompactionRequiresRebind);
    }
    if payload.turn_id.trim().is_empty() {
        return reject_to_level2(IngestRejectReason::MissingTurnIdentity);
    }
    if let Err(reason) =
        consent.validate_gate("claude", &payload.cli_version, &payload.session_id, now_ms)
    {
        return reject_to_level2(reason);
    }
    let body = match validate_candidate_body(payload.last_assistant_message.as_deref()) {
        Ok(b) => b,
        Err(reason) => return reject_to_level2(reason),
    };
    let (Ok(provider_id), Ok(conversation_key), Ok(stable_op_key)) = (
        ProviderId::parse("claude"),
        ConversationKey::parse(&payload.session_id),
        build_provider_event_key(
            "claude",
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
