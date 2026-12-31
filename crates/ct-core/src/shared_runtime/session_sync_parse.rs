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
    let mut out = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || !trimmed.starts_with('{') {
            continue;
        }
        let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
            continue;
        };
        let Some(payload) = val.get("payload") else {
            continue;
        };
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
        out.push(ParsedSessionMessage {
            source_event_id: format!("codex:{session_id}:{}", &digest[..20]),
            role,
            body: text.to_string(),
        });
    }
    out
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
