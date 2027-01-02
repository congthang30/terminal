#![allow(
    clippy::expect_used,
    clippy::panic,
    reason = "integration test assertions"
)]

use std::fs;
use std::sync::atomic::AtomicI64;
use std::sync::{Arc, Barrier};
use std::thread;

use ct_core::context::{
    ContextClock, ContextErrorCode, ContextStore, SessionId, SharedStateRuntime, StoreConfig,
    WorkspaceId, WorkspaceSessionCatalog,
};
use ct_core::shared_runtime::sync_workspace_native_sessions_report_in;

fn fake_clock(ms: i64) -> ContextClock {
    ContextClock::Fake(Arc::new(AtomicI64::new(ms)))
}

#[test]
fn r30_p1_01_cleanup_rejects_delete_while_worker_job_is_in_flight() {
    let tmp = tempfile::tempdir().expect("tmp");
    let ws_id = WorkspaceId::generate().expect("ws");
    let ws_dir = tmp.path().join(ws_id.as_str());
    fs::create_dir_all(&ws_dir).expect("mkdir");
    let clock = fake_clock(1_000_000);
    let mut cat =
        WorkspaceSessionCatalog::open(&ws_dir, ws_id.clone(), clock.clone()).expect("cat");
    let ses_a = cat.create_session("A", 1_000_000).expect("A");
    let ses_b = cat.create_session("B", 1_000_000).expect("B");
    cat.select_session(&ses_b.session_id, 2_000_000)
        .expect("select B");

    let rt = Arc::new(SharedStateRuntime::new(tmp.path().join("boot.sock")).expect("rt"));
    let entered = Arc::new(Barrier::new(2));
    let release = Arc::new(Barrier::new(2));
    let (rt_c, ws_c, db_c, ent_c, rel_c) = (
        Arc::clone(&rt),
        ws_id.clone(),
        ses_a.db_path.clone(),
        Arc::clone(&entered),
        Arc::clone(&release),
    );
    let handle = thread::spawn(move || {
        rt_c.run_on_workspace(&ws_c, &db_c, 256, move |store| {
            store.set_workspace_enabled(true)?;
            ent_c.wait();
            rel_c.wait();
            Ok(())
        })
        .expect("worker job");
    });

    entered.wait();
    // While worker job is in-flight, delete MUST fail with Busy and keep DB intact.
    let err = rt
        .delete_context_session(&ws_dir, &ws_id, &ses_a.session_id, true, 3, clock.clone())
        .expect_err("delete must fail while worker active");
    assert_eq!(err.code, ContextErrorCode::Busy);
    assert!(ses_a.db_path.is_file());

    release.wait();
    handle.join().expect("join worker job");

    // Once worker job finishes, idle worker stops cleanly and delete succeeds.
    rt.delete_context_session(&ws_dir, &ws_id, &ses_a.session_id, true, 3, clock)
        .expect("delete after idle");
    assert!(!ses_a.db_path.exists());
}

#[test]
fn r30_p1_02_long_transcript_uses_head_created_at_and_corrupt_catalog_fails_closed() {
    let tmp = tempfile::tempdir().expect("tmp");
    let ws_root = tmp.path().join("repo");
    fs::create_dir_all(&ws_root).expect("repo");
    let codex_dir = tmp
        .path()
        .join("codex")
        .join("sessions")
        .join("2027")
        .join("01")
        .join("02");
    fs::create_dir_all(&codex_dir).expect("codex dir");

    // Build a >600 KiB transcript: head is 10:00Z (older than B), tail is 12:00Z (newer than B).
    let cwd = ws_root.to_string_lossy().replace('\\', "\\\\");
    let mut big = format!(
        "{{\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"{cwd}\",\"timestamp\":\"2027-01-02T10:00:00Z\"}}}}\n"
    );
    let pad = "x".repeat(4096);
    for idx in 0..160 {
        big.push_str(&format!(
            "{{\"type\":\"event_msg\",\"timestamp\":\"2027-01-02T10:01:00Z\",\"payload\":{{\"type\":\"user_message\",\"message\":\"pad-{idx}-{pad}\"}}}}\n"
        ));
    }
    big.push_str(
        "{\"type\":\"event_msg\",\"timestamp\":\"2027-01-02T12:00:00Z\",\"payload\":{\"type\":\"user_message\",\"message\":\"tail-recent-msg\"}}\n",
    );
    assert!(big.len() > 600 * 1024);
    fs::write(codex_dir.join("rollout-long-old.jsonl"), &big).expect("write big");

    let ws_id = WorkspaceId::generate().expect("ws");
    let ws_dir = tmp.path().join("contexts").join(ws_id.as_str());
    fs::create_dir_all(&ws_dir).expect("ws_dir");
    let t_b: i64 = 1_798_887_600_000; // 2027-01-02T11:00:00Z
    let mut cat =
        WorkspaceSessionCatalog::open(&ws_dir, ws_id.clone(), fake_clock(t_b)).expect("cat");
    let ses_b = cat.create_session("B", t_b).expect("B");
    cat.select_session(&ses_b.session_id, t_b).expect("sel B");
    drop(cat);

    let mut store_b =
        ContextStore::open(&ses_b.db_path, StoreConfig::for_app(ws_id.clone())).expect("open B");
    store_b.set_workspace_enabled(true).expect("enable B");
    let rep = sync_workspace_native_sessions_report_in(
        &mut store_b,
        &ws_root,
        &tmp.path().join("agy"),
        &tmp.path().join("codex"),
        &tmp.path().join("claude"),
        t_b + 3_600_000,
    )
    .expect("sync B");
    assert_eq!(
        rep.inserted_messages, 0,
        "old long transcript must NOT bypass cutoff via tail"
    );

    // Corrupt session_catalog.sqlite -> sync must fail closed (0 inserted, failed_sessions > 0).
    fs::write(ws_dir.join("session_catalog.sqlite"), b"not-a-sqlite-db").expect("corrupt");
    let rep_corrupt = sync_workspace_native_sessions_report_in(
        &mut store_b,
        &ws_root,
        &tmp.path().join("agy"),
        &tmp.path().join("codex"),
        &tmp.path().join("claude"),
        t_b + 7_200_000,
    )
    .expect("sync corrupt");
    assert_eq!(rep_corrupt.inserted_messages, 0);
    assert!(rep_corrupt.failed_sessions > 0);
}

#[test]
fn r30_p1_03_and_p2_05_active_pane_sync_tracking_and_ordered_selection() {
    let tmp = tempfile::tempdir().expect("tmp");
    let ws_id = WorkspaceId::generate().expect("ws");
    let ws_dir = tmp.path().join(ws_id.as_str());
    fs::create_dir_all(&ws_dir).expect("mkdir");
    let clock = fake_clock(1_000_000);
    let mut cat =
        WorkspaceSessionCatalog::open(&ws_dir, ws_id.clone(), clock.clone()).expect("cat");
    let ses_a = cat.create_session("A", 1_000_000).expect("A");
    let ses_b = cat.create_session("B", 1_000_000).expect("B");
    drop(cat);

    let rt = SharedStateRuntime::new(tmp.path().join("boot3.sock")).expect("rt");
    let agent_sid = SessionId::generate().expect("sid");
    rt.track_runtime_session(
        "ws:pane1".into(),
        ws_id.clone(),
        ses_a.db_path.clone(),
        agent_sid,
    )
    .expect("track pane");
    assert_eq!(
        rt.active_pane_session_dbs(&ws_id),
        vec![ses_a.db_path.clone()]
    );

    // P2-05: newer seq=2 selects B, then out-of-order stale seq=1 for A is ignored.
    let sel_b = rt
        .select_workspace_session_ordered(&ws_dir, &ws_id, &ses_b.session_id, 2, clock.clone())
        .expect("select B");
    assert!(sel_b.is_some());
    let stale_a = rt
        .select_workspace_session_ordered(&ws_dir, &ws_id, &ses_a.session_id, 1, clock.clone())
        .expect("stale A");
    assert!(stale_a.is_none());

    let cat_check = WorkspaceSessionCatalog::open(&ws_dir, ws_id, clock).expect("reopen");
    assert_eq!(
        cat_check.get_selected_session().expect("sel").session_id,
        ses_b.session_id
    );
}
