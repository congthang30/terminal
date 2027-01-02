#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "integration test assertions"
)]

use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicI64;

use ct_core::context::{
    ContextClock, ContextStore, SharedStateRuntime, StoreConfig, WorkspaceId,
    WorkspaceSessionCatalog,
};
use ct_core::shared_runtime::sync_workspace_native_sessions_report_in;

fn write_codex_rollout(
    codex_root: &Path,
    name: &str,
    ws_root: &Path,
    timestamp_iso: Option<&str>,
    user_text: &str,
) -> std::path::PathBuf {
    let dir = codex_root
        .join("sessions")
        .join("2027")
        .join("01")
        .join("02");
    fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("mkdir codex: {e}"));
    let file = dir.join(format!("{name}.jsonl"));
    let cwd = ws_root.to_string_lossy().replace('\\', "\\\\");
    let meta = match timestamp_iso {
        Some(ts) => format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"{cwd}\",\"timestamp\":\"{ts}\"}}}}"
        ),
        None => format!("{{\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"{cwd}\"}}}}"),
    };
    let msg = format!(
        "{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"user_message\",\"message\":\"{user_text}\"}}}}"
    );
    fs::write(&file, format!("{meta}\n{msg}\n")).unwrap_or_else(|e| panic!("write rollout: {e}"));
    file
}

#[test]
fn r30_native_sync_isolation_across_sessions_delete_and_missing_timestamp() {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let ws_root = tmp.path().join("repo");
    fs::create_dir_all(&ws_root).unwrap_or_else(|e| panic!("mkdir repo: {e}"));
    let agy_root = tmp.path().join("agy");
    let codex_root = tmp.path().join("codex");
    let claude_root = tmp.path().join("claude");

    let ws_id = WorkspaceId::generate().unwrap_or_else(|e| panic!("ws id: {e}"));
    let ws_dir = tmp.path().join("contexts").join(ws_id.as_str());
    fs::create_dir_all(&ws_dir).unwrap_or_else(|e| panic!("mkdir ws_dir: {e}"));

    // 2027-01-02T10:00:00Z = 1798884000000 ms
    let t_old_iso = "2027-01-02T10:00:00Z";
    let t_ses_b_ms: i64 = 1_798_887_600_000; // 2027-01-02T11:00:00Z
    let t_new_iso = "2027-01-02T12:00:00Z";

    let old_file = write_codex_rollout(
        &codex_root,
        "rollout-old",
        &ws_root,
        Some(t_old_iso),
        "old msg from A",
    );
    let no_ts_file = write_codex_rollout(
        &codex_root,
        "rollout-nots",
        &ws_root,
        None,
        "no timestamp msg",
    );

    let clock = ContextClock::Fake(Arc::new(AtomicI64::new(t_ses_b_ms)));
    let mut cat = WorkspaceSessionCatalog::open(&ws_dir, ws_id.clone(), clock.clone())
        .unwrap_or_else(|e| panic!("open cat: {e}"));
    let def = cat
        .get_selected_session()
        .unwrap_or_else(|e| panic!("def: {e}"));

    // 1. Default session imports legacy native conversations.
    let mut store_def = ContextStore::open(&def.db_path, StoreConfig::for_app(ws_id.clone()))
        .unwrap_or_else(|e| panic!("open def: {e}"));
    store_def
        .set_workspace_enabled(true)
        .unwrap_or_else(|e| panic!("enable def: {e}"));
    let rep_def = sync_workspace_native_sessions_report_in(
        &mut store_def,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        t_ses_b_ms - 1000,
    )
    .unwrap_or_else(|e| panic!("sync def: {e}"));
    assert!(rep_def.inserted_messages >= 2);
    drop(store_def);

    // 2. Create session B at 11:00Z and select it.
    let ses_b = cat
        .create_session("Session B", t_ses_b_ms)
        .unwrap_or_else(|e| panic!("create B: {e}"));
    cat.select_session(&ses_b.session_id, t_ses_b_ms)
        .unwrap_or_else(|e| panic!("select B: {e}"));

    // 3. Resume/append to old_file (file mtime is now newer than B, but it is linked to Default!).
    let mut old_raw = fs::read_to_string(&old_file).unwrap_or_else(|e| panic!("read old: {e}"));
    old_raw.push_str("{\"type\":\"event_msg\",\"payload\":{\"type\":\"user_message\",\"message\":\"resumed old\"}}\n");
    fs::write(&old_file, old_raw).unwrap_or_else(|e| panic!("append old: {e}"));

    // Also add an unlinked conversation with NO trustworthy timestamp -> must be skipped in B!
    let unlinked_nots = write_codex_rollout(
        &codex_root,
        "rollout-unlinked-nots",
        &ws_root,
        None,
        "unverified no ts",
    );

    // And add a brand-new conversation created at 12:00Z (>= B.created_at) -> MUST be imported in B!
    let new_file = write_codex_rollout(
        &codex_root,
        "rollout-new",
        &ws_root,
        Some(t_new_iso),
        "fresh msg in B",
    );

    let mut store_b = ContextStore::open(&ses_b.db_path, StoreConfig::for_app(ws_id.clone()))
        .unwrap_or_else(|e| panic!("open B: {e}"));
    store_b
        .set_workspace_enabled(true)
        .unwrap_or_else(|e| panic!("enable B: {e}"));
    let rep_b = sync_workspace_native_sessions_report_in(
        &mut store_b,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        t_ses_b_ms + 3_600_000,
    )
    .unwrap_or_else(|e| panic!("sync B: {e}"));
    assert_eq!(rep_b.inserted_messages, 1);

    // 4. Delete Default session -> tombstones remain in catalog -> rescan B must NOT re-import old_file!
    let runtime = SharedStateRuntime::new(tmp.path().join("boot3.sock"))
        .unwrap_or_else(|e| panic!("runtime: {e}"));
    runtime
        .delete_context_session(&ws_dir, &ws_id, &def.session_id, true, 3, clock)
        .unwrap_or_else(|e| panic!("delete Default: {e}"));

    // Original native transcript files remain untouched on disk!
    assert!(old_file.is_file());
    assert!(no_ts_file.is_file());
    assert!(unlinked_nots.is_file());
    assert!(new_file.is_file());

    let rep_b_after = sync_workspace_native_sessions_report_in(
        &mut store_b,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        t_ses_b_ms + 7_200_000,
    )
    .unwrap_or_else(|e| panic!("rescan B: {e}"));
    assert_eq!(rep_b_after.inserted_messages, 0);
}
