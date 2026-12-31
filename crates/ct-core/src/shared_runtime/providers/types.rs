use serde::{Deserialize, Serialize};

use crate::context::{ContextError, ProviderId};
use crate::shared_runtime::conversations::{
    CaptureConfidence, CaptureMethod, ConversationRole, MessageCompletionState,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryMethod {
    BeforePromptHook,
    SessionStartContext,
    StructuredInjection,
    InstructionIntegration,
    ProviderSdk,
    LocalHelper,
    McpRetrieval,
    SharedContextFile,
    ManualHandoff,
    Unsupported,
}

impl DeliveryMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BeforePromptHook => "before_prompt_hook",
            Self::SessionStartContext => "session_start_context",
            Self::StructuredInjection => "structured_injection",
            Self::InstructionIntegration => "instruction_integration",
            Self::ProviderSdk => "provider_sdk",
            Self::LocalHelper => "local_helper",
            Self::McpRetrieval => "mcp_retrieval",
            Self::SharedContextFile => "shared_context_file",
            Self::ManualHandoff => "manual_handoff",
            Self::Unsupported => "unsupported",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, ContextError> {
        serde_json::from_str(&format!("\"{raw}\""))
            .map_err(|_| ContextError::incompatible("stored delivery method invalid"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    Available,
    Retrieved,
    Compiled,
    Delivered,
    Acknowledged,
    Stale,
    Failed,
    Unsupported,
}

impl DeliveryState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Available => "available",
            Self::Retrieved => "retrieved",
            Self::Compiled => "compiled",
            Self::Delivered => "delivered",
            Self::Acknowledged => "acknowledged",
            Self::Stale => "stale",
            Self::Failed => "failed",
            Self::Unsupported => "unsupported",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, ContextError> {
        serde_json::from_str(&format!("\"{raw}\""))
            .map_err(|_| ContextError::incompatible("stored delivery state invalid"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryModeClass {
    AutomaticInjection,
    AgentInitiatedRetrieval,
    InstructionBasedRetrieval,
    ManualRetrieval,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderCapabilityProfile {
    pub provider_id: String,
    pub best_capture_method: CaptureMethod,
    pub best_delivery_method: DeliveryMethod,
    pub delivery_mode_class: DeliveryModeClass,
    pub supports_mcp_disabled: bool,
    pub preserves_native_tui: bool,
    pub limitations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParsedProviderEvent {
    pub provider_id: ProviderId,
    pub provider_session_id: Option<String>,
    pub provider_conversation_id: Option<String>,
    pub source_event_id: String,
    pub role: ConversationRole,
    pub body: String,
    pub completion: MessageCompletionState,
    pub capture_method: CaptureMethod,
    pub confidence: CaptureConfidence,
    pub source_timestamp: Option<i64>,
}

pub fn default_provider_capabilities() -> Vec<ProviderCapabilityProfile> {
    vec![
        ProviderCapabilityProfile {
            provider_id: "codex".into(),
            best_capture_method: CaptureMethod::NativeHook,
            best_delivery_method: DeliveryMethod::BeforePromptHook,
            delivery_mode_class: DeliveryModeClass::AutomaticInjection,
            supports_mcp_disabled: true,
            preserves_native_tui: true,
            limitations: vec![
                "Native hooks require explicit user/project hook registration; interactive TUI capture without hooks degrades to session rollout files or manual share.".into(),
            ],
        },
        ProviderCapabilityProfile {
            provider_id: "claude".into(),
            best_capture_method: CaptureMethod::NativeHook,
            best_delivery_method: DeliveryMethod::BeforePromptHook,
            delivery_mode_class: DeliveryModeClass::AutomaticInjection,
            supports_mcp_disabled: true,
            preserves_native_tui: true,
            limitations: vec![
                "SubagentStop and StopFailure events must be ignored; automatic injection relies on SessionStart/UserPromptSubmit hooks.".into(),
            ],
        },
        ProviderCapabilityProfile {
            provider_id: "agy".into(),
            best_capture_method: CaptureMethod::StructuredStream,
            best_delivery_method: DeliveryMethod::LocalHelper,
            delivery_mode_class: DeliveryModeClass::ManualRetrieval,
            supports_mcp_disabled: true,
            preserves_native_tui: true,
            limitations: vec![
                "Agy Stop hook does not expose verified final response text directly (Level 3 hook auto-publish remains UNSUPPORTED); structured stream-json works in headless/print mode.".into(),
            ],
        },
        ProviderCapabilityProfile {
            provider_id: "gemini".into(),
            best_capture_method: CaptureMethod::NativeHook,
            best_delivery_method: DeliveryMethod::BeforePromptHook,
            delivery_mode_class: DeliveryModeClass::AutomaticInjection,
            supports_mcp_disabled: true,
            preserves_native_tui: true,
            limitations: vec![
                "Gemini CLI binary is not installed on this verification host; live native hook execution remains UNVERIFIED.".into(),
            ],
        },
    ]
}
