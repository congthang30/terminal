#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::fs;

use ct_core::context::{ContextStore, StoreConfig, WorkspaceId};
use ct_core::shared_runtime::{NativeSyncStatus, sync_workspace_native_sessions_report_in};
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

#[test]
fn m10_01_corrupted_provider_db_reports_failure_while_missing_providers_report_unavailable() {
    let dir = tempdir().expect("tmp");
    let ws_root = dir.path().join("repo");
    let agy_root = dir.path().join("agy");
    let codex_root = dir.path().join("codex");
    let claude_root = dir.path().join("claude");
    fs::create_dir_all(&ws_root).expect("ws");

    let db = dir.path().join("context.sqlite");
    let ws_id = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws_id)).expect("store");
    store.set_workspace_enabled(true).expect("enable");

    // 1. No providers installed -> Unavailable, NOT Failed
    let r_unavail = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        1_000,
    )
    .expect("sync unavail");
    assert_eq!(r_unavail.failed_sessions, 0);
    assert_eq!(r_unavail.status(), NativeSyncStatus::Unavailable);

    // 2. Corrupted Agy summaries DB (Codex M9 reproducer!) -> Failed with last_error
    fs::create_dir_all(&agy_root).expect("agy dir");
    fs::write(
        agy_root.join("conversation_summaries.db"),
        b"not a valid sqlite file",
    )
    .expect("corrupt db");
    let r_corrupt = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        2_000,
    )
    .expect("sync corrupt");
    assert!(
        r_corrupt.failed_sessions >= 1,
        "corrupted provider db must report failure"
    );
    assert!(r_corrupt.last_error.is_some());
    assert_eq!(r_corrupt.status(), NativeSyncStatus::Failed);

    // 3. Valid SQLite DB with malformed workspace_uris JSON -> Failed
    fs::remove_file(agy_root.join("conversation_summaries.db")).expect("rm");
    let conn = rusqlite::Connection::open(agy_root.join("conversation_summaries.db")).expect("db");
    conn.execute_batch(
        "CREATE TABLE conversation_summaries (conversation_id TEXT, workspace_uris TEXT, last_modified_time INTEGER);
         INSERT INTO conversation_summaries VALUES ('c1', '{bad-json', 100);",
    )
    .expect("seed");
    drop(conn);
    let r_bad_json = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        3_000,
    )
    .expect("sync bad json");
    assert!(r_bad_json.failed_sessions >= 1);
    assert_eq!(r_bad_json.status(), NativeSyncStatus::Failed);
}

#[test]
#[ignore = "M10-06 incremental batch replay benchmark run explicitly"]
fn m10_06_benchmark_incremental_batch_replay_duplicate_ratios() {
    use std::fmt::Write as _;
    use std::time::Instant;

    let dir = tempdir().expect("tmp");
    let ws_root = dir.path().join("repo");
    let agy_root = dir.path().join("agy");
    let codex_root = dir.path().join("codex");
    let claude_root = dir.path().join("claude");
    fs::create_dir_all(&ws_root).expect("ws");
    fs::create_dir_all(codex_root.join("sessions/2026/12/31")).expect("codex");
    let db = dir.path().join("context.sqlite");
    let ws_id = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws_id)).expect("store");
    store.set_workspace_enabled(true).expect("enable");

    let rollout = codex_root.join("sessions/2026/12/31/rollout-bench.jsonl");
    let root_str = ws_root.to_string_lossy().to_string();
    let make_doc = |count: usize| {
        let mut buf = format!(
            "{}\n",
            serde_json::json!({ "type": "session_meta", "payload": { "cwd": root_str } })
        );
        for i in 0..count {
            let line = serde_json::json!({
                "type": "response_item",
                "payload": { "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": format!("Reply message number {i} with realistic payload text for replay benchmarking.") }] }
            });
            writeln!(buf, "{line}").expect("write");
        }
        buf
    };

    // 0% duplicate (initial 200 messages)
    fs::write(&rollout, make_doc(200)).expect("w200");
    let t0 = Instant::now();
    let r0 = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        10_000,
    )
    .expect("0%");
    let d0 = t0.elapsed();
    assert_eq!(r0.inserted_messages, 200);

    // 100% duplicate (200/200 existing)
    let t100 = Instant::now();
    let r100 = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        20_000,
    )
    .expect("100%");
    let d100 = t100.elapsed();
    assert_eq!(r100.inserted_messages, 0);
    assert_eq!(r100.duplicate_messages, 200);

    // 99% duplicate (200 existing + 2 new = 202)
    fs::write(&rollout, make_doc(202)).expect("w202");
    let t99 = Instant::now();
    let r99 = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        30_000,
    )
    .expect("99%");
    let d99 = t99.elapsed();
    assert_eq!(r99.inserted_messages, 2);
    assert_eq!(r99.duplicate_messages, 200);

    // 90% duplicate (202 existing + 22 new = 224)
    fs::write(&rollout, make_doc(224)).expect("w224");
    let t90 = Instant::now();
    let r90 = sync_workspace_native_sessions_report_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        40_000,
    )
    .expect("90%");
    let d90 = t90.elapsed();
    assert_eq!(r90.inserted_messages, 22);
    assert_eq!(r90.duplicate_messages, 202);

    eprintln!(
        "M10-06 BENCH: 0%_dup(200)={:.2}ms | 90%_dup(224,22new)={:.2}ms | 99%_dup(202,2new)={:.2}ms | 100%_dup(200,0new)={:.2}ms",
        d0.as_secs_f64() * 1000.0,
        d90.as_secs_f64() * 1000.0,
        d99.as_secs_f64() * 1000.0,
        d100.as_secs_f64() * 1000.0,
    );
}
