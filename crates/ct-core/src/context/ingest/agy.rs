use crate::context::ingest::{
    AutoPublishConsent, IngestDecision, IngestRejectReason, Level3SupportStatus, ShareLevel,
};

pub const AGY_LEVEL3_STATUS: Level3SupportStatus = Level3SupportStatus::Unsupported;
pub const AGY_LEVEL3_REASON: &str = "Agy Stop hook does not provide a verified final assistant response text field; reading transcriptPath to guess final output is forbidden. Use Level 2 (Explicit Agent Publish) or Level 1 (Manual Share).";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgyServerMode {
    IsolatedNoServer,
    SharedServer,
}

pub fn evaluate_agy_stop_hook(
    _raw_json: &str,
    _consent: &AutoPublishConsent,
    _now_ms: i64,
) -> IngestDecision {
    // WHY: Per R7.0 gate and MVP.md, Agy Level 3 is explicitly NO-GO / UNSUPPORTED.
    IngestDecision::Reject {
        reason: IngestRejectReason::UnsupportedProviderLevel3,
        fallback: ShareLevel::Level2ExplicitTool,
    }
}

pub fn allows_continuous_thread_grant(
    mode: AgyServerMode,
    has_per_call_conversation_proof: bool,
) -> bool {
    match mode {
        AgyServerMode::IsolatedNoServer => true,
        AgyServerMode::SharedServer => has_per_call_conversation_proof,
    }
}
