use serde_json::Value;

use crate::context::digest::sha256_hex;
use crate::context::{ContextError, ProviderId};
use crate::shared_runtime::conversations::{
    CaptureConfidence, CaptureMethod, ConversationRole, MessageCompletionState,
};

use super::types::ParsedProviderEvent;

pub fn parse_agy_stream_json(ndjson: &str) -> Result<Vec<ParsedProviderEvent>, ContextError> {
    let provider = ProviderId::parse("agy")?;
    let mut events = Vec::new();
    let mut session_id: Option<String> = None;
    for (idx, raw_line) in ndjson.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || !line.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if session_id.is_none() {
            session_id = extract_str(&val, &["session_id", "conversation_id", "conversationId"])
                .or_else(|| {
                    val.get("result")
                        .and_then(|r| extract_str(r, &["conversation_id", "session_id"]))
                });
        }
        let event_type = val
            .get("type")
            .or_else(|| val.get("event"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_ascii_lowercase();
        let role_field = val
            .get("role")
            .and_then(Value::as_str)
            .or_else(|| {
                val.get("message")
                    .and_then(|m| m.get("role"))
                    .and_then(Value::as_str)
            })
            .unwrap_or_default()
            .to_ascii_lowercase();

        // Never capture hidden reasoning / thinking blocks.
        if event_type.contains("thought") || event_type.contains("reason") {
            continue;
        }
        if event_type == "result"
            || event_type == "final"
            || event_type == "assistant"
            || role_field == "assistant"
        {
            let target = val
                .get("result")
                .filter(|r| r.is_object())
                .unwrap_or(&val);
            let Some(text) = extract_visible_text(target) else {
                continue;
            };
            let is_final = event_type == "result"
                || event_type == "final"
                || val.get("is_final").and_then(Value::as_bool).unwrap_or(true);
            let event_id = extract_str(&val, &["event_id", "id", "uuid"]).unwrap_or_else(|| {
                let d = sha256_hex(format!("agy|{idx}|{text}").as_bytes());
                format!("agy_stream_{}", &d[..24])
            });
            events.push(ParsedProviderEvent {
                provider_id: provider.clone(),
                provider_session_id: session_id.clone(),
                provider_conversation_id: session_id.clone(),
                source_event_id: event_id,
                role: ConversationRole::Assistant,
                body: text,
                completion: if is_final {
                    MessageCompletionState::Final
                } else {
                    MessageCompletionState::Partial
                },
                capture_method: CaptureMethod::StructuredStream,
                confidence: CaptureConfidence::Verified,
                source_timestamp: val.get("timestamp").and_then(Value::as_i64),
            });
        } else if role_field == "user" || event_type == "user" || event_type == "prompt" {
            let Some(text) = extract_visible_text(&val) else {
                continue;
            };
            let event_id = extract_str(&val, &["event_id", "id", "uuid"]).unwrap_or_else(|| {
                let d = sha256_hex(format!("agy_user|{idx}|{text}").as_bytes());
                format!("agy_user_{}", &d[..24])
            });
            events.push(ParsedProviderEvent {
                provider_id: provider.clone(),
                provider_session_id: session_id.clone(),
                provider_conversation_id: session_id.clone(),
                source_event_id: event_id,
                role: ConversationRole::User,
                body: text,
                completion: MessageCompletionState::Final,
                capture_method: CaptureMethod::StructuredStream,
                confidence: CaptureConfidence::Verified,
                source_timestamp: val.get("timestamp").and_then(Value::as_i64),
            });
        }
    }
    Ok(events)
}

pub fn parse_codex_json_stream(ndjson: &str) -> Result<Vec<ParsedProviderEvent>, ContextError> {
    let provider = ProviderId::parse("codex")?;
    let mut events = Vec::new();
    let mut thread_id: Option<String> = None;
    for (idx, raw_line) in ndjson.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || !line.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if thread_id.is_none() {
            thread_id = extract_str(&val, &["thread_id", "session_id"]);
        }
        let ev_type = val.get("type").and_then(Value::as_str).unwrap_or_default();
        if ev_type == "item.completed"
            && let Some(item) = val.get("item")
        {
            let item_type = item.get("type").and_then(Value::as_str).unwrap_or_default();
            if item_type == "agent_message"
                && let Some(text) = extract_visible_text(item)
            {
                let item_id = extract_str(item, &["id"]).unwrap_or_else(|| {
                    let d = sha256_hex(format!("codex|{idx}|{text}").as_bytes());
                    format!("codex_msg_{}", &d[..24])
                });
                events.push(ParsedProviderEvent {
                    provider_id: provider.clone(),
                    provider_session_id: thread_id.clone(),
                    provider_conversation_id: thread_id.clone(),
                    source_event_id: item_id,
                    role: ConversationRole::Assistant,
                    body: text,
                    completion: MessageCompletionState::Final,
                    capture_method: CaptureMethod::StructuredStream,
                    confidence: CaptureConfidence::Verified,
                    source_timestamp: val.get("timestamp").and_then(Value::as_i64),
                });
            }
        }
    }
    Ok(events)
}

pub fn parse_provider_hook_payload(
    provider: &str,
    raw_json: &str,
) -> Result<Option<ParsedProviderEvent>, ContextError> {
    let provider_id = ProviderId::parse(provider)?;
    let val: Value = serde_json::from_str(raw_json)
        .map_err(|_| ContextError::invalid("provider hook payload must be valid JSON"))?;
    let hook_event = extract_str(&val, &["hook_event_name", "event", "type"]).unwrap_or_default();
    let session_id = extract_str(&val, &["session_id", "conversation_id", "thread_id"]);
    let (role, body, completion) = match hook_event.as_str() {
        "UserPromptSubmit" | "BeforeAgent" => {
            let Some(prompt) = extract_str(&val, &["prompt", "user_prompt", "lastUserInput"])
            else {
                return Ok(None);
            };
            (
                ConversationRole::User,
                prompt,
                MessageCompletionState::Final,
            )
        }
        "Stop" | "AfterAgent" => {
            if val
                .get("stop_hook_active")
                .and_then(Value::as_bool)
                .unwrap_or(false)
            {
                return Ok(None);
            }
            let Some(reply) = extract_str(
                &val,
                &["last_assistant_message", "prompt_response", "response"],
            ) else {
                return Ok(None);
            };
            (
                ConversationRole::Assistant,
                reply,
                MessageCompletionState::Final,
            )
        }
        _ => return Ok(None),
    };
    let turn_id = extract_str(&val, &["turn_id", "event_id", "id"]).unwrap_or_else(|| {
        let d = sha256_hex(format!("{provider}|{hook_event}|{body}").as_bytes());
        format!("hook_{}", &d[..24])
    });
    Ok(Some(ParsedProviderEvent {
        provider_id,
        provider_session_id: session_id.clone(),
        provider_conversation_id: session_id,
        source_event_id: turn_id,
        role,
        body,
        completion,
        capture_method: CaptureMethod::NativeHook,
        confidence: CaptureConfidence::Verified,
        source_timestamp: val.get("timestamp").and_then(Value::as_i64),
    }))
}

fn extract_str(val: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(s) = val.get(*key).and_then(Value::as_str) {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

fn extract_visible_text(val: &Value) -> Option<String> {
    if let Some(s) = extract_str(val, &["result", "text", "response", "content"]) {
        return Some(s);
    }
    if let Some(arr) = val
        .get("content")
        .or_else(|| val.get("message").and_then(|m| m.get("content")))
        .and_then(Value::as_array)
    {
        let mut parts = Vec::new();
        for item in arr {
            let kind = item.get("type").and_then(Value::as_str).unwrap_or("text");
            if kind == "thinking" || kind == "reasoning" {
                continue;
            }
            if let Some(t) = item.get("text").and_then(Value::as_str)
                && !t.trim().is_empty()
            {
                parts.push(t.trim().to_string());
            }
        }
        if !parts.is_empty() {
            return Some(parts.join("\n"));
        }
    }
    None
}
