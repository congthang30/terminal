use serde_json::Value;

use crate::context::digest::sha256_hex;
use crate::shared_runtime::conversations::ConversationRole;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedSessionMessage {
    pub source_event_id: String,
    pub role: ConversationRole,
    pub body: String,
}

// Extracts only explicit user inputs and user-visible final model responses (never hidden thinking).
pub(crate) fn parse_agy_transcript_jsonl(conv_id: &str, raw: &str) -> Vec<ParsedSessionMessage> {
    let mut out = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        if val.get("status").and_then(Value::as_str) != Some("DONE") {
            continue;
        }
        let kind = val.get("type").and_then(Value::as_str).unwrap_or("");
        let source = val.get("source").and_then(Value::as_str).unwrap_or("");
        let step = val
            .get("step_index")
            .and_then(Value::as_i64)
            .unwrap_or(idx as i64);
        let Some(raw_content) = val.get("content").and_then(Value::as_str) else {
            continue;
        };
        if kind == "USER_INPUT" && source == "USER_EXPLICIT" {
            let cleaned = strip_user_request_tags(raw_content);
            if !cleaned.is_empty() {
                out.push(ParsedSessionMessage {
                    source_event_id: format!("agy:{conv_id}:step:{step}"),
                    role: ConversationRole::User,
                    body: cleaned,
                });
            }
        } else if kind == "PLANNER_RESPONSE" && source == "MODEL" {
            let cleaned = raw_content.trim();
            if !cleaned.is_empty() {
                out.push(ParsedSessionMessage {
                    source_event_id: format!("agy:{conv_id}:step:{step}"),
                    role: ConversationRole::Assistant,
                    body: cleaned.to_string(),
                });
            }
        }
    }
    out
}

pub(crate) fn parse_codex_rollout_jsonl(session_id: &str, raw: &str) -> Vec<ParsedSessionMessage> {
    let mut modern = Vec::new();
    let mut legacy = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let top_type = val.get("type").and_then(Value::as_str).unwrap_or("");
        let Some(payload) = val.get("payload") else {
            continue;
        };
        if top_type == "response_item" {
            if let Some(msg) = parse_codex_response_item(session_id, idx, payload) {
                modern.push(msg);
            }
            continue;
        }
        let ptype = payload.get("type").and_then(Value::as_str).unwrap_or("");
        let role = match ptype {
            "user_message" => ConversationRole::User,
            "agent_message" => ConversationRole::Assistant,
            _ => continue,
        };
        let text = payload
            .get("message")
            .or_else(|| payload.get("text"))
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or("");
        if text.is_empty() {
            continue;
        }
        let digest = sha256_hex(format!("{session_id}|{idx}|{ptype}|{text}").as_bytes());
        legacy.push(ParsedSessionMessage {
            source_event_id: format!("codex:{session_id}:{}", &digest[..20]),
            role,
            body: text.to_string(),
        });
    }
    if !modern.is_empty() { modern } else { legacy }
}

fn parse_codex_response_item(
    session_id: &str,
    idx: usize,
    payload: &Value,
) -> Option<ParsedSessionMessage> {
    if payload.get("type").and_then(Value::as_str) != Some("message") {
        return None;
    }
    let role_str = payload.get("role").and_then(Value::as_str)?;
    let role = match role_str {
        "user" => ConversationRole::User,
        "assistant" => {
            let phase = payload.get("phase").and_then(Value::as_str);
            if phase.is_some_and(|p| p != "final_answer") {
                return None;
            }
            ConversationRole::Assistant
        }
        _ => return None,
    };
    let arr = payload.get("content").and_then(Value::as_array)?;
    let mut parts = Vec::new();
    for item in arr {
        let ctype = item.get("type").and_then(Value::as_str).unwrap_or("");
        let allowed = match role {
            ConversationRole::User => ctype == "input_text",
            ConversationRole::Assistant => ctype == "output_text" || ctype == "text",
            _ => false,
        };
        if !allowed {
            continue;
        }
        let Some(text) = item.get("text").and_then(Value::as_str) else {
            continue;
        };
        let cleaned = text.trim();
        if cleaned.is_empty() {
            continue;
        }
        if role == ConversationRole::User && is_codex_injected_user_wrapper(cleaned) {
            continue;
        }
        parts.push(cleaned.to_string());
    }
    if parts.is_empty() {
        return None;
    }
    let body = parts.join("\n");
    let source_event_id = payload
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(|id| format!("codex:{session_id}:item:{id}"))
        .unwrap_or_else(|| {
            let d = sha256_hex(format!("{session_id}|{idx}|{role_str}|{body}").as_bytes());
            format!("codex:{session_id}:{}", &d[..20])
        });
    Some(ParsedSessionMessage {
        source_event_id,
        role,
        body,
    })
}

fn is_codex_injected_user_wrapper(text: &str) -> bool {
    text.starts_with("<environment_context>")
        || text.starts_with("<permissions instructions>")
        || text.starts_with("<collaboration_mode>")
        || text.starts_with("<turn_aborted>")
        || text.starts_with("# AGENTS.md")
}

pub(crate) fn parse_claude_project_jsonl(session_id: &str, raw: &str) -> Vec<ParsedSessionMessage> {
    let mut out = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let kind = val.get("type").and_then(Value::as_str).unwrap_or("");
        let role = match kind {
            "user" => ConversationRole::User,
            "assistant" => ConversationRole::Assistant,
            _ => continue,
        };
        let Some(msg) = val.get("message") else {
            continue;
        };
        let Some(text) = extract_claude_visible_text(msg) else {
            continue;
        };
        let ev_key = val
            .get("uuid")
            .and_then(Value::as_str)
            .map(|u| format!("claude:{session_id}:{u}"))
            .unwrap_or_else(|| {
                let d = sha256_hex(format!("{session_id}|{idx}|{text}").as_bytes());
                format!("claude:{session_id}:{}", &d[..20])
            });
        out.push(ParsedSessionMessage {
            source_event_id: ev_key,
            role,
            body: text,
        });
    }
    out
}

fn strip_user_request_tags(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(start) = trimmed.find("<USER_REQUEST>") {
        let after = &trimmed[start + "<USER_REQUEST>".len()..];
        let body = after
            .find("</USER_REQUEST>")
            .map_or(after, |end| &after[..end]);
        return body.trim().to_string();
    }
    trimmed.to_string()
}

fn extract_claude_visible_text(msg: &Value) -> Option<String> {
    if let Some(s) = msg.get("content").and_then(Value::as_str) {
        let t = s.trim();
        return (!t.is_empty()).then(|| t.to_string());
    }
    let arr = msg.get("content").and_then(Value::as_array)?;
    let mut parts = Vec::new();
    for item in arr {
        if item.get("type").and_then(Value::as_str) == Some("text")
            && let Some(t) = item.get("text").and_then(Value::as_str)
        {
            let trimmed = t.trim();
            if !trimmed.is_empty() {
                parts.push(trimmed.to_string());
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join("\n"))
}
