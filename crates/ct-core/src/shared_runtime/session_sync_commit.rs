use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::context::digest::sha256_hex;
use crate::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
};
use crate::shared_runtime::conversations::{
    CaptureConfidence, CaptureMessageInput, CaptureMethod, ConversationSharingScope,
    CreateConversationInput, MessageCompletionState,
};
use crate::shared_runtime::identity::{
    AgentPermissionScope, AgentRuntimeStatus, RegisterAgentInstance,
};
use crate::shared_runtime::session_ops::SessionVerificationEvidence;
use crate::shared_runtime::session_sync_parse::ParsedSessionMessage;
use crate::shared_runtime::sessions::{NativeIdentityStatus, StartSessionInput};

pub(crate) fn commit_synced_messages(
    store: &mut ContextStore,
    provider: &str,
    display_name: &str,
    native_sid: &str,
    msgs: &[ParsedSessionMessage],
    activity_ms: i64,
) -> usize {
    if msgs.is_empty() {
        return 0;
    }
    let Ok(provider_id) = ProviderId::parse(provider) else {
        return 0;
    };
    let hash = sha256_hex(format!("{provider}|{native_sid}").as_bytes());
    let short = &hash[..16];
    let (Ok(instance_id), Ok(agent_id), Ok(session_id), Ok(conv_id)) = (
        AgentInstanceId::parse(format!("ag_{provider}_sync")),
        AgentId::parse(format!("agent_{provider}_sync")),
        SessionId::parse(format!("ses_{provider}_{short}")),
        ConversationId::parse(format!("cv_{provider}_{short}")),
    ) else {
        return 0;
    };

    if !ensure_sync_agent_and_session(
        store,
        provider,
        display_name,
        native_sid,
        &provider_id,
        &agent_id,
        &instance_id,
        &session_id,
        activity_ms,
    ) {
        return 0;
    }

    if let Err(err) = store.create_conversation(CreateConversationInput {
        conversation_id: conv_id.clone(),
        session_id,
        provider_conversation_id: Some(native_sid.chars().take(240).collect()),
        thread_id: None,
        sharing_scope: ConversationSharingScope::FullConversationShared,
        started_at: activity_ms.saturating_sub(msgs.len() as i64),
    }) {
        tracing::debug!(error = %err, "synced conversation create skipped (already exists)");
    }

    // Place the newest message at `activity_ms` so sorting by last_activity_at DESC picks the latest session.
    let base_ts = activity_ms.saturating_sub(msgs.len().saturating_sub(1) as i64);
    let mut inserted = 0usize;
    for (idx, msg) in msgs.iter().enumerate() {
        let Ok(mid) = MessageId::generate() else {
            continue;
        };
        let ts = base_ts.saturating_add(idx as i64);
        if let Ok(rec) = store.capture_conversation_message(CaptureMessageInput {
            message_id: mid,
            conversation_id: conv_id.clone(),
            role: msg.role,
            source_timestamp: Some(ts),
            source_event_id: msg.source_event_id.clone(),
            body: msg.body.clone(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::SessionFile,
            confidence: CaptureConfidence::Verified,
            captured_at: ts,
            agent_instance_id: Some(instance_id.clone()),
        }) && !rec.was_duplicate
        {
            inserted += 1;
        }
    }
    inserted
}

#[allow(
    clippy::too_many_arguments,
    reason = "internal helper consolidating idempotent agent + verified session setup"
)]
fn ensure_sync_agent_and_session(
    store: &mut ContextStore,
    provider: &str,
    display_name: &str,
    native_sid: &str,
    provider_id: &ProviderId,
    agent_id: &AgentId,
    instance_id: &AgentInstanceId,
    session_id: &SessionId,
    now_ms: i64,
) -> bool {
    if store.get_agent_instance(instance_id).is_err()
        && store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: agent_id.clone(),
                instance_id: instance_id.clone(),
                provider_id: provider_id.clone(),
                display_name: display_name.to_string(),
                terminal_id: format!("tui-{provider}"),
                capabilities: Vec::new(),
                permission_scope: AgentPermissionScope::FullConversationShared,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms,
            })
            .is_err()
    {
        return false;
    }
    if store.get_runtime_session(session_id).is_err() {
        if store
            .start_runtime_session(StartSessionInput {
                session_id: session_id.clone(),
                instance_id: instance_id.clone(),
                provider_session_id: None,
                terminal_id: format!("tui-{provider}"),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: now_ms,
            })
            .is_err()
        {
            return false;
        }
        if store
            .verify_runtime_session(
                session_id,
                SessionVerificationEvidence {
                    provider_id: provider_id.clone(),
                    provider_session_id: native_sid.chars().take(240).collect(),
                    source_method: CaptureMethod::SessionFile,
                    verified_at: now_ms,
                },
            )
            .is_err()
        {
            return false;
        }
    }
    true
}

pub(crate) fn canonical_dir_str(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    normalize_dir_str(&resolved.to_string_lossy())
}

pub(crate) fn normalize_dir_str(raw: &str) -> String {
    let t = raw.trim().replace("%20", " ");
    if t == "/" {
        "/".to_string()
    } else {
        t.trim_end_matches('/').to_string()
    }
}

pub(crate) fn file_mtime_ms(path: &Path, fallback_ms: i64) -> i64 {
    let Ok(meta) = fs::metadata(path) else {
        return fallback_ms;
    };
    let Ok(mtime) = meta.modified() else {
        return fallback_ms;
    };
    let Ok(dur) = mtime.duration_since(UNIX_EPOCH) else {
        return fallback_ms;
    };
    i64::try_from(dur.as_millis())
        .unwrap_or(fallback_ms)
        .min(fallback_ms)
}

pub(crate) fn read_tail_utf8(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let start = len.saturating_sub(max_bytes);
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    file.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

pub(crate) fn collect_jsonl(
    dir: &Path,
    depth: usize,
    limit: usize,
    out: &mut Vec<(PathBuf, SystemTime)>,
) {
    if depth == 0 || out.len() >= limit {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut items: Vec<(String, PathBuf, fs::Metadata)> = entries
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            let name = e.file_name().to_string_lossy().into_owned();
            Some((name, e.path(), meta))
        })
        .collect();
    // Sort descending by name so YYYY/MM/DD date folders and newest rollouts are scanned first.
    items.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, path, meta) in items {
        if out.len() >= limit {
            break;
        }
        if meta.is_dir() {
            collect_jsonl(&path, depth - 1, limit, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            let mtime = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((path, mtime));
        }
    }
}

pub(crate) fn codex_file_has_cwd(path: &Path, norm_root: &str, raw_root: &str) -> bool {
    let Ok(file) = File::open(path) else {
        return false;
    };
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    for _ in 0..12 {
        line.clear();
        let Ok(n) = reader.read_line(&mut line) else {
            break;
        };
        if n == 0 {
            break;
        }
        if line.len() > 512 * 1024 {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        let found = val
            .get("payload")
            .and_then(|p| p.get("cwd"))
            .or_else(|| val.get("cwd"))
            .and_then(serde_json::Value::as_str);
        if let Some(dir) = found {
            let d = normalize_dir_str(dir);
            return d == norm_root || d == raw_root;
        }
    }
    false
}
