use std::io::ErrorKind;
use std::path::Path;

use crate::context::{ContextError, ContextStore};
use crate::shared_runtime::session_sync_commit::commit_synced_messages;
use crate::shared_runtime::session_sync_fs::{
    canonical_dir_str, codex_file_has_cwd, collect_jsonl, file_mtime_ms, find_latest_jsonl,
    normalize_dir_str, query_agy_matched_conversations, read_tail_utf8,
};
use crate::shared_runtime::session_sync_parse::{
    parse_agy_transcript_jsonl, parse_claude_project_jsonl, parse_codex_rollout_jsonl,
};
use crate::views::agents_records::encode_claude_project_dir;

const MAX_SYNC_FILE_BYTES: u64 = 512 * 1024;
const MAX_AGY_CONVERSATIONS: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativeSyncStatus {
    Unavailable,
    Idle,
    Synced,
    Failed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NativeSyncReport {
    pub available_providers: usize,
    pub scanned_sessions: usize,
    pub inserted_messages: usize,
    pub duplicate_messages: usize,
    pub failed_sessions: usize,
    pub last_error: Option<String>,
}

impl NativeSyncReport {
    pub(crate) fn record_failure(&mut self, msg: String) {
        self.failed_sessions += 1;
        self.last_error = Some(msg);
    }

    pub fn status(&self) -> NativeSyncStatus {
        if self.failed_sessions > 0 {
            NativeSyncStatus::Failed
        } else if self.inserted_messages > 0 {
            NativeSyncStatus::Synced
        } else if self.available_providers == 0 && self.scanned_sessions == 0 {
            NativeSyncStatus::Unavailable
        } else {
            NativeSyncStatus::Idle
        }
    }
}

/// Read-only, workspace-scoped live transcript sync with structured error reporting.
pub fn sync_workspace_native_sessions_report(
    store: &mut ContextStore,
    workspace_root: &Path,
    now_ms: i64,
) -> Result<NativeSyncReport, ContextError> {
    if !store.workspace_state()?.enabled {
        return Ok(NativeSyncReport::default());
    }
    let Some(home) = dirs::home_dir() else {
        return Ok(NativeSyncReport::default());
    };
    sync_workspace_native_sessions_report_in(
        store,
        workspace_root,
        &home.join(".gemini").join("antigravity-cli"),
        &home.join(".codex"),
        &home.join(".claude"),
        now_ms,
    )
}

/// Read-only, workspace-scoped live transcript sync for native TUI sessions (Agy, Codex, Claude).
/// Strictly opt-in: does nothing unless the workspace has Shared Context enabled.
pub fn sync_workspace_native_sessions(
    store: &mut ContextStore,
    workspace_root: &Path,
    now_ms: i64,
) -> Result<usize, ContextError> {
    Ok(sync_workspace_native_sessions_report(store, workspace_root, now_ms)?.inserted_messages)
}

pub fn sync_workspace_native_sessions_in(
    store: &mut ContextStore,
    workspace_root: &Path,
    agy_root: &Path,
    codex_root: &Path,
    claude_root: &Path,
    now_ms: i64,
) -> Result<usize, ContextError> {
    Ok(sync_workspace_native_sessions_report_in(
        store,
        workspace_root,
        agy_root,
        codex_root,
        claude_root,
        now_ms,
    )?
    .inserted_messages)
}

pub fn sync_workspace_native_sessions_report_in(
    store: &mut ContextStore,
    workspace_root: &Path,
    agy_root: &Path,
    codex_root: &Path,
    claude_root: &Path,
    now_ms: i64,
) -> Result<NativeSyncReport, ContextError> {
    if !store.workspace_state()?.enabled {
        return Ok(NativeSyncReport::default());
    }
    let norm_root = canonical_dir_str(workspace_root);
    let raw_root = normalize_dir_str(&workspace_root.to_string_lossy());
    let mut report = NativeSyncReport::default();
    sync_agy_workspace(store, agy_root, &norm_root, &raw_root, now_ms, &mut report);
    sync_codex_workspace(
        store,
        codex_root,
        &norm_root,
        &raw_root,
        now_ms,
        &mut report,
    );
    sync_claude_workspace(
        store,
        claude_root,
        &norm_root,
        &raw_root,
        now_ms,
        &mut report,
    );
    if report.inserted_messages > 0
        && let Err(err) = store.checkpoint_wal()
    {
        tracing::debug!(error = %err, "wal checkpoint after live session sync skipped");
    }
    Ok(report)
}

fn sync_agy_workspace(
    store: &mut ContextStore,
    agy_root: &Path,
    norm_root: &str,
    raw_root: &str,
    now_ms: i64,
    report: &mut NativeSyncReport,
) {
    let db_path = agy_root.join("conversation_summaries.db");
    if !db_path.is_file() {
        return;
    }
    report.available_providers += 1;
    let uri_norm = format!("file://{norm_root}");
    let uri_raw = format!("file://{raw_root}");
    let (matched, errors) =
        query_agy_matched_conversations(&db_path, &uri_norm, &uri_raw, MAX_AGY_CONVERSATIONS);
    for err in errors {
        report.record_failure(err);
    }
    for conv_id in matched {
        let logs = agy_root
            .join("brain")
            .join(&conv_id)
            .join(".system_generated")
            .join("logs");
        let full = logs.join("transcript_full.jsonl");
        let path = if full.is_file() {
            full
        } else {
            logs.join("transcript.jsonl")
        };
        let raw = match read_tail_utf8(&path, MAX_SYNC_FILE_BYTES) {
            Ok(text) => text,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => {
                report.record_failure(format!("agy transcript read failed: {:?}", err.kind()));
                continue;
            }
        };
        let activity_ms = file_mtime_ms(&path, now_ms);
        let msgs = parse_agy_transcript_jsonl(&conv_id, &raw);
        commit_synced_messages(store, "agy", "Agy 01", &conv_id, &msgs, activity_ms, report);
    }
}

fn sync_codex_workspace(
    store: &mut ContextStore,
    codex_root: &Path,
    norm_root: &str,
    raw_root: &str,
    now_ms: i64,
    report: &mut NativeSyncReport,
) {
    let sessions_dir = codex_root.join("sessions");
    if !sessions_dir.is_dir() {
        return;
    }
    report.available_providers += 1;
    let mut files = Vec::new();
    collect_jsonl(&sessions_dir, 4, 80, &mut files);
    files.sort_by_key(|(_, mtime)| std::cmp::Reverse(*mtime));
    let mut matched = 0usize;
    for (path, _) in files.into_iter().take(24) {
        if !codex_file_has_cwd(&path, norm_root, raw_root) {
            continue;
        }
        let raw = match read_tail_utf8(&path, MAX_SYNC_FILE_BYTES) {
            Ok(text) => text,
            Err(err) => {
                report.record_failure(format!("codex rollout read failed: {:?}", err.kind()));
                continue;
            }
        };
        let sid = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("codex_rollout");
        let activity_ms = file_mtime_ms(&path, now_ms);
        let msgs = parse_codex_rollout_jsonl(sid, &raw);
        commit_synced_messages(store, "codex", "Codex 01", sid, &msgs, activity_ms, report);
        matched += 1;
        if matched >= MAX_AGY_CONVERSATIONS {
            break;
        }
    }
}

fn sync_claude_workspace(
    store: &mut ContextStore,
    claude_root: &Path,
    norm_root: &str,
    raw_root: &str,
    now_ms: i64,
    report: &mut NativeSyncReport,
) {
    for root in [norm_root, raw_root] {
        let dir = claude_root
            .join("projects")
            .join(encode_claude_project_dir(root));
        if !dir.is_dir() {
            continue;
        }
        report.available_providers += 1;
        let latest = match find_latest_jsonl(&dir) {
            Ok(v) => v,
            Err(err) => {
                report.record_failure(format!("claude project dir read failed: {:?}", err.kind()));
                return;
            }
        };
        if let Some(path) = latest {
            let raw = match read_tail_utf8(&path, MAX_SYNC_FILE_BYTES) {
                Ok(text) => text,
                Err(err) => {
                    report
                        .record_failure(format!("claude transcript read failed: {:?}", err.kind()));
                    return;
                }
            };
            let sid = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("claude_session");
            let activity_ms = file_mtime_ms(&path, now_ms);
            let msgs = parse_claude_project_jsonl(sid, &raw);
            commit_synced_messages(
                store,
                "claude",
                "Claude 01",
                sid,
                &msgs,
                activity_ms,
                report,
            );
            return;
        }
    }
}
