use std::fs::File;
use std::io::Read;
use std::path::Path;

use ct_core::context::ingest::{
    AutoPublishConsent, IngestDecision, IngestRejectReason, agy::evaluate_agy_stop_hook,
    claude::evaluate_claude_stop_hook, codex::evaluate_codex_stop_hook, commit_hook_candidate,
    gemini::evaluate_gemini_after_agent_hook,
};
use ct_core::context::{
    Actor, ConnectionId, ContextErrorCode, ContextStore, EntrySource, GrantId, ProviderId,
    PublishReceipt, StoreConfig, WorkspaceRegistry,
};

pub const MAX_HOOK_STDIN_BYTES: usize = 64 * 1024;
pub const MAX_CONSENT_FILE_BYTES: usize = 16 * 1024;

#[derive(Debug)]
pub enum HookRunOutcome {
    Persisted(PublishReceipt),
    Replayed(PublishReceipt),
    Rejected(IngestRejectReason),
    Unsupported(IngestRejectReason),
    AuthDenied(String),
    StorageFailed(String),
    InvalidInput(String),
}

pub fn read_bounded_consent_file(path: &Path) -> Result<AutoPublishConsent, String> {
    let file = File::open(path).map_err(|_| "failed opening consent file".to_string())?;
    let mut buf = Vec::new();
    let cap = u64::try_from(MAX_CONSENT_FILE_BYTES + 1).unwrap_or(16385);
    file.take(cap)
        .read_to_end(&mut buf)
        .map_err(|_| "failed reading consent file".to_string())?;
    if buf.len() > MAX_CONSENT_FILE_BYTES {
        return Err("consent file exceeds 16 KiB limit".to_string());
    }
    serde_json::from_slice(&buf).map_err(|_| "invalid consent JSON".to_string())
}

pub fn evaluate_hook_stdin(
    provider: &str,
    consent: &AutoPublishConsent,
    now_ms: i64,
    mut reader: impl Read,
) -> Result<IngestDecision, String> {
    let mut buf = Vec::new();
    let cap = u64::try_from(MAX_HOOK_STDIN_BYTES + 1).unwrap_or(65537);
    reader
        .by_ref()
        .take(cap)
        .read_to_end(&mut buf)
        .map_err(|_| "failed reading hook payload".to_string())?;
    if buf.len() > MAX_HOOK_STDIN_BYTES {
        return Err("hook payload exceeds 64 KiB cap".to_string());
    }
    let raw = String::from_utf8(buf).map_err(|_| "hook payload is not utf-8".to_string())?;
    let decision = match provider {
        "codex" => evaluate_codex_stop_hook(&raw, consent, now_ms),
        "claude" => evaluate_claude_stop_hook(&raw, consent, now_ms),
        "agy" => evaluate_agy_stop_hook(&raw, consent, now_ms),
        "gemini" => evaluate_gemini_after_agent_hook(&raw, consent, now_ms),
        _ => return Err("unsupported hook provider".to_string()),
    };
    Ok(decision)
}

#[allow(
    clippy::too_many_arguments,
    reason = "executes full bounded hook evaluation and atomic SQLite commit"
)]
pub fn evaluate_and_commit_hook(
    provider: &str,
    consent: &AutoPublishConsent,
    db_override: Option<&Path>,
    grant_id: Option<&GrantId>,
    connection_id: Option<&ConnectionId>,
    principal: Option<&str>,
    now_ms: i64,
    reader: impl Read,
) -> HookRunOutcome {
    let decision = match evaluate_hook_stdin(provider, consent, now_ms, reader) {
        Ok(d) => d,
        Err(msg) => return HookRunOutcome::InvalidInput(msg),
    };
    let candidate = match decision {
        IngestDecision::Accept(c) => c,
        IngestDecision::Reject {
            reason: IngestRejectReason::UnsupportedProviderLevel3,
            ..
        } => return HookRunOutcome::Unsupported(IngestRejectReason::UnsupportedProviderLevel3),
        IngestDecision::Reject { reason, .. } => return HookRunOutcome::Rejected(reason),
    };
    let db_path = match db_override {
        Some(p) => p.to_path_buf(),
        None => match WorkspaceRegistry::default_location() {
            Ok(reg) => reg.db_path_for(&consent.workspace_id),
            Err(e) => return HookRunOutcome::StorageFailed(e.to_string()),
        },
    };
    let (Some(gid), Some(cid)) = (grant_id, connection_id) else {
        return HookRunOutcome::AuthDenied("missing --grant-id or --connection-id".into());
    };
    let mut store = match ContextStore::open(
        &db_path,
        StoreConfig::for_adapter(consent.workspace_id.clone()),
    ) {
        Ok(s) => s,
        Err(e) => return HookRunOutcome::StorageFailed(e.to_string()),
    };
    let prov = ProviderId::parse(provider).ok();
    let actor = Actor::bound_agent(
        gid.clone(),
        principal.unwrap_or(provider),
        format!("{provider} (hook)"),
        prov,
        cid.clone(),
        Some(candidate.conversation_key.clone()),
        EntrySource::Hook,
    );
    for attempt in 0..6u8 {
        match commit_hook_candidate(&mut store, &actor, &consent.thread_id, candidate.clone()) {
            Ok(rec) if rec.replayed => return HookRunOutcome::Replayed(rec),
            Ok(rec) => return HookRunOutcome::Persisted(rec),
            Err(err) if err.code == ContextErrorCode::Busy && attempt < 5 => {
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(err)
                if matches!(
                    err.code,
                    ContextErrorCode::Denied | ContextErrorCode::Unbound
                ) =>
            {
                return HookRunOutcome::AuthDenied(err.to_string());
            }
            Err(err) => return HookRunOutcome::StorageFailed(err.to_string()),
        }
    }
    HookRunOutcome::StorageFailed("database busy after retries".into())
}
