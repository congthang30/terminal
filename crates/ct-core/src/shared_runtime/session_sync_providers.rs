use std::path::Path;

use crate::context::ContextStore;
use crate::shared_runtime::session_sync::{
    MAX_AGY_CONVERSATIONS, MAX_SYNC_FILE_BYTES, MAX_SYNC_HEAD_BYTES, NativeSyncReport,
};
use crate::shared_runtime::session_sync_commit::commit_synced_messages;
use crate::shared_runtime::session_sync_fs::{
    codex_file_has_cwd, collect_jsonl, file_mtime_ms, find_latest_jsonl, read_head_utf8,
    read_tail_utf8,
};
use crate::shared_runtime::session_sync_parse::{
    ParsedSessionMessage, parse_claude_project_jsonl, parse_codex_rollout_jsonl,
};
use crate::shared_runtime::session_sync_time::{
    NativeSyncScope, extract_claude_created_at_ms, extract_codex_created_at_ms,
};
use crate::views::agents_records::encode_claude_project_dir;

pub(crate) struct SyncCandidate<'a> {
    pub provider: &'a str,
    pub display_name: &'a str,
    pub native_sid: &'a str,
    pub created_ms: Option<i64>,
    pub activity_ms: i64,
}

pub(crate) fn commit_if_allowed(
    store: &mut ContextStore,
    cand: &SyncCandidate<'_>,
    msgs: &[ParsedSessionMessage],
    now_ms: i64,
    scope: Option<&mut NativeSyncScope>,
    report: &mut NativeSyncReport,
) {
    if let Some(sc) = scope.as_deref()
        && !sc.should_sync(store, cand.provider, cand.native_sid, cand.created_ms)
    {
        return;
    }
    let before = report.inserted_messages + report.duplicate_messages;
    commit_synced_messages(
        store,
        cand.provider,
        cand.display_name,
        cand.native_sid,
        msgs,
        cand.activity_ms,
        report,
    );
    if report.inserted_messages + report.duplicate_messages > before
        && let Some(sc) = scope
    {
        sc.record_synced(cand.provider, cand.native_sid, now_ms);
    }
}

pub(crate) fn sync_codex_workspace(
    store: &mut ContextStore,
    codex_root: &Path,
    norm_root: &str,
    raw_root: &str,
    now_ms: i64,
    mut scope: Option<&mut NativeSyncScope>,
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
        let head = match read_head_utf8(&path, MAX_SYNC_HEAD_BYTES) {
            Ok(text) => text,
            Err(err) => {
                report.record_failure(format!("codex rollout head read failed: {:?}", err.kind()));
                continue;
            }
        };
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
        let cand = SyncCandidate {
            provider: "codex",
            display_name: "Codex 01",
            native_sid: sid,
            created_ms: extract_codex_created_at_ms(&head),
            activity_ms: file_mtime_ms(&path, now_ms),
        };
        let msgs = parse_codex_rollout_jsonl(sid, &raw);
        commit_if_allowed(store, &cand, &msgs, now_ms, scope.as_deref_mut(), report);
        matched += 1;
        if matched >= MAX_AGY_CONVERSATIONS {
            break;
        }
    }
}

pub(crate) fn sync_claude_workspace(
    store: &mut ContextStore,
    claude_root: &Path,
    norm_root: &str,
    raw_root: &str,
    now_ms: i64,
    mut scope: Option<&mut NativeSyncScope>,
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
            let head = match read_head_utf8(&path, MAX_SYNC_HEAD_BYTES) {
                Ok(text) => text,
                Err(err) => {
                    report.record_failure(format!(
                        "claude transcript head read failed: {:?}",
                        err.kind()
                    ));
                    return;
                }
            };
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
            let cand = SyncCandidate {
                provider: "claude",
                display_name: "Claude 01",
                native_sid: sid,
                created_ms: extract_claude_created_at_ms(&head),
                activity_ms: file_mtime_ms(&path, now_ms),
            };
            let msgs = parse_claude_project_jsonl(sid, &raw);
            commit_if_allowed(store, &cand, &msgs, now_ms, scope.as_deref_mut(), report);
            return;
        }
    }
}
