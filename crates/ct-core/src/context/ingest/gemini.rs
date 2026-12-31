use serde::{Deserialize, Serialize};

use crate::context::identity::{ConversationKey, ProviderId};
use crate::context::ingest::{
    AutoPublishConsent, IngestDecision, IngestRejectReason, Level3SupportStatus,
    VerifiedHookCandidate, build_provider_event_key, reject_to_level2, validate_candidate_body,
};

pub const GEMINI_LEVEL3_STATUS: Level3SupportStatus = Level3SupportStatus::OptInGuarded;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct GeminiAfterAgentPayload {
    pub hook_event_name: String,
    pub cli_version: String,
    pub session_id: String,
    pub turn_id: String,
    #[serde(default)]
    pub output_ordinal: u32,
    pub prompt_response: Option<String>,
    pub terminal_status: String,
    #[serde(default)]
    pub is_retry: bool,
    #[serde(default)]
    pub is_forked: bool,
}

pub fn evaluate_gemini_after_agent_hook(
    raw_json: &str,
    consent: &AutoPublishConsent,
    now_ms: i64,
) -> IngestDecision {
    let Ok(payload) = serde_json::from_str::<GeminiAfterAgentPayload>(raw_json) else {
        return reject_to_level2(IngestRejectReason::UnknownSchema);
    };
    if payload.hook_event_name != "AfterAgent" {
        return reject_to_level2(IngestRejectReason::NonTerminalOrContinuation);
    }
    if payload.is_retry {
        return reject_to_level2(IngestRejectReason::NonTerminalOrContinuation);
    }
    if payload.is_forked {
        return reject_to_level2(IngestRejectReason::ForkOrCompactionRequiresRebind);
    }
    if payload.terminal_status != "success" {
        return reject_to_level2(IngestRejectReason::FailureOrCancelledTurn);
    }
    if payload.turn_id.trim().is_empty() {
        return reject_to_level2(IngestRejectReason::MissingTurnIdentity);
    }
    if let Err(reason) =
        consent.validate_gate("gemini", &payload.cli_version, &payload.session_id, now_ms)
    {
        return reject_to_level2(reason);
    }
    let body = match validate_candidate_body(payload.prompt_response.as_deref()) {
        Ok(b) => b,
        Err(reason) => return reject_to_level2(reason),
    };
    let (Ok(provider_id), Ok(conversation_key), Ok(stable_op_key)) = (
        ProviderId::parse("gemini"),
        ConversationKey::parse(&payload.session_id),
        build_provider_event_key(
            "gemini",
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
