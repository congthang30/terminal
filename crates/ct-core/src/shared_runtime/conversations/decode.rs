use crate::context::ContextError;

use super::types::{CaptureConfidence, CaptureMethod, ConversationRole, MessageCompletionState};

pub(super) fn parse_role(raw: &str) -> Result<ConversationRole, ContextError> {
    match raw {
        "user" => Ok(ConversationRole::User),
        "assistant" => Ok(ConversationRole::Assistant),
        "tool_summary" => Ok(ConversationRole::ToolSummary),
        _ => Err(ContextError::incompatible("stored message role invalid")),
    }
}

pub(super) fn parse_completion(raw: &str) -> Result<MessageCompletionState, ContextError> {
    match raw {
        "partial" => Ok(MessageCompletionState::Partial),
        "final" => Ok(MessageCompletionState::Final),
        "interrupted" => Ok(MessageCompletionState::Interrupted),
        "edited" => Ok(MessageCompletionState::Edited),
        "superseded" => Ok(MessageCompletionState::Superseded),
        _ => Err(ContextError::incompatible(
            "stored completion state invalid",
        )),
    }
}

pub(super) fn parse_method(raw: &str) -> Result<CaptureMethod, ContextError> {
    match raw {
        "native_hook" => Ok(CaptureMethod::NativeHook),
        "session_file" => Ok(CaptureMethod::SessionFile),
        "structured_stream" => Ok(CaptureMethod::StructuredStream),
        "mcp_manual" => Ok(CaptureMethod::McpManual),
        "shared_file" => Ok(CaptureMethod::SharedFile),
        "terminal_fallback" => Ok(CaptureMethod::TerminalFallback),
        "user_entry" => Ok(CaptureMethod::UserEntry),
        _ => Err(ContextError::incompatible("stored capture method invalid")),
    }
}

pub(super) fn parse_confidence(raw: &str) -> Result<CaptureConfidence, ContextError> {
    match raw {
        "verified" => Ok(CaptureConfidence::Verified),
        "high" => Ok(CaptureConfidence::High),
        "ambiguous" => Ok(CaptureConfidence::Ambiguous),
        "low" => Ok(CaptureConfidence::Low),
        "unknown" => Ok(CaptureConfidence::Unknown),
        _ => Err(ContextError::incompatible(
            "stored capture confidence invalid",
        )),
    }
}
