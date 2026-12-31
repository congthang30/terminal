#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::fs;

use ct_core::context::{ContextStore, StoreConfig, WorkspaceId};
use ct_core::shared_runtime::sync_workspace_native_sessions_report_in;
use tempfile::tempdir;

#[test]
fn m9_03_and_m9_06_sync_report_tracks_failures_and_never_reopens_unchanged_ended_session() {
    let dir = tempdir().expect("tmp");
    let ws_root = dir.path().join("repo");
    let agy_root = dir.path().join("agy");
    let codex_root = dir.path().join("codex");
    let claude_root = dir.path().join("claude");
    fs::create_dir_all(&ws_root).expect("ws");
    fs::create_dir_all(codex_root.join("sessions/2026/12/31")).expect("codex dir");

    let db = dir.path().join("context.sqlite");
    let ws_id = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws_id)).expect("store");
    store.set_workspace_enabled(true).expect("enable");

    let root_str = ws_root.to_string_lossy().to_string();
    let rollout = codex_root.join("sessions/2026/12/31/rollout-m9-test.jsonl");
    let meta = serde_json::json!({ "type": "session_meta", "payload": { "cwd": root_str } });
    let msg1 = serde_json::json!({
        "type": "response_item",
        "payload": { "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "Initial reply" }] }
    });
    fs::write(&rollout, format!("{meta}\n{msg1}\n")).expect("w1");

    let r1 = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        1_000_000,
    )
    .expect("sync 1");
    assert_eq!(r1.scanned_sessions, 1);
    assert_eq!(r1.inserted_messages, 1);
    assert_eq!(r1.failed_sessions, 0);
    assert!(r1.last_error.is_none());

    let sid = store.list_runtime_sessions(true).expect("s")[0]
        .session_id
        .clone();

    // Cleanup closes the idle session after >24h
    let day2 = 1_000_000 + 25 * 3600 * 1000;
    assert_eq!(
        store
            .cleanup_orphan_sessions(day2 - 24 * 3600 * 1000, day2)
            .expect("cleanup"),
        1
    );
    assert!(
        store
            .get_runtime_session(&sid)
            .expect("s")
            .ended_at
            .is_some()
    );

    // M9-06: Re-syncing the UNCHANGED transcript MUST NOT reopen the ended session!
    let r2 = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        day2 + 1000,
    )
    .expect("sync unchanged");
    assert_eq!(r2.inserted_messages, 0);
    assert_eq!(r2.duplicate_messages, 1);
    assert_eq!(r2.failed_sessions, 0);
    assert!(
        store
            .get_runtime_session(&sid)
            .expect("s")
            .ended_at
            .is_some(),
        "unchanged transcript must NOT reopen an ended orphan session"
    );

    // M9-03: Rejecting the session and syncing MUST report failed_sessions > 0 and last_error
    store
        .reject_runtime_session(&sid, day2 + 2000)
        .expect("reject");
    let r3 = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        day2 + 3000,
    )
    .expect("sync rejected");
    assert_eq!(
        r3.failed_sessions, 1,
        "rejected session must be reported as failed"
    );
    assert!(r3.last_error.is_some(), "last_error must be populated");
}
