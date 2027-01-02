use std::io::{self, Read};
use std::path::PathBuf;
use std::process::ExitCode;

use ct_core::context::{
    AgentInstanceId, ContextClock, ContextSessionId, ContextStore, MessageId, ProviderId,
    StoreConfig, WorkspaceId, acquire_external_session_access,
};
use ct_core::shared_runtime::{
    CaptureConfidence, CaptureMessageInput, CaptureMethod, ConversationRole,
    MessageCompletionState, ParsedProviderEvent, parse_agy_stream_json, parse_codex_json_stream,
    parse_provider_hook_payload,
};

use crate::runtime_cli_deliver::run_deliver;
use crate::runtime_cli_setup::{
    ensure_agent_registered, ensure_conversation, ensure_session, parse_scope,
};

pub fn try_run_runtime_cli(args: &[String]) -> Option<ExitCode> {
    let first = args.first().map(String::as_str)?;
    match first {
        "--runtime-capture" => Some(run_capture(&args[1..])),
        "--runtime-deliver" => Some(run_deliver(&args[1..])),
        _ => None,
    }
}

pub(crate) fn flag_val(args: &[String], flag: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == flag).map(|w| w[1].clone())
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn run_capture(args: &[String]) -> ExitCode {
    let (Some(db), Some(ws_raw), Some(provider_raw), Some(inst_raw)) = (
        flag_val(args, "--db"),
        flag_val(args, "--workspace-id"),
        flag_val(args, "--provider"),
        flag_val(args, "--instance-id"),
    ) else {
        eprintln!(
            "usage: --runtime-capture --db <path> --workspace-id <id> --provider <id> --instance-id <id> [--display-name <name>] [--session-id <id>] [--conversation-id <id>] [--role user|assistant] [--event-id <id>] [--stream-json | --hook-json | --text <msg>]"
        );
        return ExitCode::from(2);
    };
    let (Ok(ws_id), Ok(provider_id), Ok(instance_id)) = (
        WorkspaceId::parse(ws_raw),
        ProviderId::parse(&provider_raw),
        AgentInstanceId::parse(&inst_raw),
    ) else {
        eprintln!("invalid id parameter");
        return ExitCode::from(2);
    };
    let explicit_cses = match flag_val(args, "--context-session") {
        Some(raw) => match ContextSessionId::parse(raw) {
            Ok(id) => Some(id),
            Err(_) => {
                eprintln!("invalid context session id");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let db_path = PathBuf::from(db);
    let session_access = match acquire_external_session_access(
        &db_path,
        &ws_id,
        "cli_capture",
        explicit_cses.as_ref(),
    ) {
        Ok(access) => access,
        Err(e) => {
            eprintln!("context session unavailable: {e}");
            return ExitCode::from(1);
        }
    };
    let mut store = match ContextStore::open_existing(&db_path, StoreConfig::for_adapter(ws_id)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("store open failed: {e}");
            return ExitCode::from(1);
        }
    };
    let now_ms = ContextClock::System.now_ms();
    let display_name = flag_val(args, "--display-name").unwrap_or_else(|| provider_raw.clone());
    let scope = parse_scope(flag_val(args, "--scope").as_deref());
    if let Err(code) = ensure_agent_registered(
        &mut store,
        &instance_id,
        &provider_id,
        display_name,
        flag_val(args, "--terminal-id").unwrap_or_else(|| "cli-runtime".into()),
        scope,
        now_ms,
    ) {
        return code;
    }

    let raw_input = match read_capture_payload(args) {
        Ok(v) => v,
        Err(code) => return code,
    };
    let parsed_events = match parse_events(
        args,
        &provider_raw,
        &provider_id,
        &instance_id,
        &raw_input,
        now_ms,
    ) {
        Ok(v) => v,
        Err(code) => return code,
    };
    if parsed_events.is_empty() {
        return ExitCode::SUCCESS;
    }

    let session_id = match ensure_session(
        &mut store,
        args,
        &instance_id,
        &provider_id,
        parsed_events
            .first()
            .and_then(|e| e.provider_session_id.clone()),
        now_ms,
    ) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let conv_id = match ensure_conversation(&mut store, args, &session_id, scope, now_ms) {
        Ok(c) => c,
        Err(code) => return code,
    };

    let mut captured_count = 0usize;
    for ev in parsed_events {
        if ev.body.is_empty() {
            continue;
        }
        let Ok(msg_id) = MessageId::generate() else {
            return ExitCode::from(1);
        };
        if let Err(e) = store.capture_conversation_message(CaptureMessageInput {
            message_id: msg_id,
            conversation_id: conv_id.clone(),
            role: ev.role,
            source_timestamp: ev.source_timestamp,
            source_event_id: ev.source_event_id,
            body: ev.body,
            completion: ev.completion,
            capture_method: ev.capture_method,
            confidence: ev.confidence,
            captured_at: now_ms,
            agent_instance_id: Some(instance_id.clone()),
        }) {
            eprintln!("capture failed: {e}");
            return ExitCode::from(1);
        }
        captured_count += 1;
    }
    if captured_count > 0 {
        session_access.touch_activity(now_ms);
    }
    println!(
        "{}",
        serde_json::json!({
            "captured": captured_count,
            "session_id": session_id.as_str(),
            "conversation_id": conv_id.as_str(),
        })
    );
    ExitCode::SUCCESS
}

fn read_capture_payload(args: &[String]) -> Result<String, ExitCode> {
    if let Some(t) = flag_val(args, "--text") {
        return Ok(t);
    }
    let mut buf = String::new();
    io::stdin().read_to_string(&mut buf).map_err(|_| {
        eprintln!("failed reading stdin");
        ExitCode::from(2)
    })?;
    Ok(buf)
}

fn parse_events(
    args: &[String],
    provider_raw: &str,
    provider_id: &ProviderId,
    instance_id: &AgentInstanceId,
    raw_input: &str,
    now_ms: i64,
) -> Result<Vec<ParsedProviderEvent>, ExitCode> {
    if has_flag(args, "--stream-json") {
        let res = if provider_raw == "agy" {
            parse_agy_stream_json(raw_input)
        } else {
            parse_codex_json_stream(raw_input)
        };
        return res.map_err(|e| {
            eprintln!("stream parse failed: {e}");
            ExitCode::from(2)
        });
    }
    if has_flag(args, "--hook-json") {
        return parse_provider_hook_payload(provider_raw, raw_input)
            .map(|opt| opt.into_iter().collect())
            .map_err(|e| {
                eprintln!("hook parse failed: {e}");
                ExitCode::from(2)
            });
    }
    let role = match flag_val(args, "--role").as_deref() {
        Some("assistant") => ConversationRole::Assistant,
        Some("tool_summary") => ConversationRole::ToolSummary,
        _ => ConversationRole::User,
    };
    let event_id = flag_val(args, "--event-id").unwrap_or_else(|| format!("evt_{now_ms}"));
    let native_sid = flag_val(args, "--provider-session-id")
        .unwrap_or_else(|| format!("native_{}", instance_id.as_str()));
    Ok(vec![ParsedProviderEvent {
        provider_id: provider_id.clone(),
        provider_session_id: Some(native_sid.clone()),
        provider_conversation_id: Some(native_sid),
        source_event_id: event_id,
        role,
        body: raw_input.trim().to_string(),
        completion: MessageCompletionState::Final,
        capture_method: CaptureMethod::StructuredStream,
        confidence: CaptureConfidence::Verified,
        source_timestamp: Some(now_ms),
    }])
}
