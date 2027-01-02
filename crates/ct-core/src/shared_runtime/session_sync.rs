use std::io::ErrorKind;
use std::path::Path;

use crate::context::{ContextError, ContextStore};
use crate::shared_runtime::session_sync_fs::{
    canonical_dir_str, file_mtime_ms, normalize_dir_str, query_agy_matched_conversations,
    read_head_utf8, read_tail_utf8,
};
use crate::shared_runtime::session_sync_parse::parse_agy_transcript_jsonl;
use crate::shared_runtime::session_sync_providers::{
    SyncCandidate, commit_if_allowed, sync_claude_workspace, sync_codex_workspace,
};
use crate::shared_runtime::session_sync_time::{NativeSyncScope, extract_agy_created_at_ms};

pub(crate) const MAX_SYNC_FILE_BYTES: u64 = 512 * 1024;
pub(crate) const MAX_SYNC_HEAD_BYTES: u64 = 16 * 1024;
pub(crate) const MAX_AGY_CONVERSATIONS: usize = 3;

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
    let mut scope = match NativeSyncScope::open_for_store(store) {
        Ok(sc) => sc,
        Err(err) => {
            report.record_failure(format!("context session scope unavailable: {err}"));
            return Ok(report);
        }
    };
    sync_agy_workspace(
        store,
        agy_root,
        &norm_root,
        &raw_root,
        now_ms,
        scope.as_mut(),
        &mut report,
    );
    sync_codex_workspace(
        store,
        codex_root,
        &norm_root,
        &raw_root,
        now_ms,
        scope.as_mut(),
        &mut report,
    );
    sync_claude_workspace(
        store,
        claude_root,
        &norm_root,
        &raw_root,
        now_ms,
        scope.as_mut(),
        &mut report,
    );
    if report.inserted_messages > 0 {
        if let Some(sc) = scope.as_mut() {
            sc.touch_activity(now_ms);
        }
        if let Err(err) = store.checkpoint_wal() {
            tracing::debug!(error = %err, "wal checkpoint after live session sync skipped");
        }
    }
    Ok(report)
}

fn sync_agy_workspace(
    store: &mut ContextStore,
    agy_root: &Path,
    norm_root: &str,
    raw_root: &str,
    now_ms: i64,
    mut scope: Option<&mut NativeSyncScope>,
    report: &mut NativeSyncReport,
) {
    let db_path = agy_root.join("conversation_summaries.db");
    if !db_path.is_file() {
        return;
    }
    report.available_providers += 1;
    let (matched, errors) =
        query_agy_matched_conversations(&db_path, norm_root, raw_root, MAX_AGY_CONVERSATIONS);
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
        let head = match read_head_utf8(&path, MAX_SYNC_HEAD_BYTES) {
            Ok(text) => text,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => {
                report.record_failure(format!("agy transcript head read failed: {:?}", err.kind()));
                continue;
            }
        };
        let raw = match read_tail_utf8(&path, MAX_SYNC_FILE_BYTES) {
            Ok(text) => text,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => {
                report.record_failure(format!("agy transcript read failed: {:?}", err.kind()));
                continue;
            }
        };
        let cand = SyncCandidate {
            provider: "agy",
            display_name: "Agy 01",
            native_sid: &conv_id,
            created_ms: extract_agy_created_at_ms(&head),
            activity_ms: file_mtime_ms(&path, now_ms),
        };
        let msgs = parse_agy_transcript_jsonl(&conv_id, &raw);
        commit_if_allowed(store, &cand, &msgs, now_ms, scope.as_deref_mut(), report);
    }
}
