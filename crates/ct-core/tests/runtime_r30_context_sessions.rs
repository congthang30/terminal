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
    Actor, ContextClock, ContextErrorCode, ContextSessionId, ContextSessionLifecycle, ContextStore,
    EntryKind, OperationIdentity, PublishInput, SharedStateRuntime, StoreConfig, WorkspaceId,
    WorkspaceSessionCatalog, acquire_external_session_access,
};

fn fake_clock(ms: i64) -> (Arc<AtomicI64>, ContextClock) {
    let atom = Arc::new(AtomicI64::new(ms));
    let clock = ContextClock::Fake(Arc::clone(&atom));
    (atom, clock)
}

fn seed_legacy_store(db_path: &Path, ws_id: &WorkspaceId, body: &str) {
    let mut store = ContextStore::open(db_path, StoreConfig::for_app(ws_id.clone()))
        .unwrap_or_else(|e| panic!("open legacy store: {e}"));
    store
        .set_workspace_enabled(true)
        .unwrap_or_else(|e| panic!("enable legacy ws: {e}"));
    let thr = store
        .create_thread("Legacy Thread")
        .unwrap_or_else(|e| panic!("create thread: {e}"));
    let op = OperationIdentity::mint_manual().unwrap_or_else(|e| panic!("mint op: {e}"));
    store
        .publish(
            &Actor::human("User"),
            &op,
            PublishInput {
                thread_id: thr.id,
                kind: EntryKind::Requirement,
                body: body.to_string(),
                title: Some("Legacy Doc".into()),
                summary: None,
                tags: Vec::new(),
                task_id: None,
                parents: Vec::new(),
                supersedes: None,
                details: None,
                source_turn: None,
                audience_principals: None,
                verification_status: None,
                allow_duplicate_intent: false,
            },
        )
        .unwrap_or_else(|e| panic!("publish legacy: {e}"));
}

#[test]
fn r30_legacy_upgrade_and_multi_session_worker_routing() {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let ws_id = WorkspaceId::generate().unwrap_or_else(|e| panic!("ws id: {e}"));
    let ws_dir = tmp.path().join(ws_id.as_str());
    fs::create_dir_all(&ws_dir).unwrap_or_else(|e| panic!("mkdir: {e}"));
    let legacy_db = ws_dir.join("context.sqlite");
    seed_legacy_store(&legacy_db, &ws_id, "legacy-body-123");

    let (_, clock) = fake_clock(1_000_000);
    let mut cat = WorkspaceSessionCatalog::open(&ws_dir, ws_id.clone(), clock.clone())
        .unwrap_or_else(|e| panic!("open catalog: {e}"));
    // Idempotent reopen preserves Default as selected and unpinned.
    cat.ensure_default_session_registered()
        .unwrap_or_else(|e| panic!("re-register: {e}"));
    let def = cat
        .get_selected_session()
        .unwrap_or_else(|e| panic!("selected: {e}"));
    assert!(def.is_legacy_default);
    assert!(def.is_selected);
    assert!(!def.is_pinned);
    assert_eq!(def.db_path, legacy_db);

    // Create clean session B and select it.
    let ses_b = cat
        .create_session("Feature B", 2_000_000)
        .unwrap_or_else(|e| panic!("create B: {e}"));
    cat.select_session(&ses_b.session_id, 2_000_000)
        .unwrap_or_else(|e| panic!("select B: {e}"));
    assert_ne!(ses_b.db_path, legacy_db);

    // Route workers independently by (WorkspaceId, ContextSessionId): A and B stay isolated.
    let runtime = SharedStateRuntime::new(tmp.path().join("boot.sock"))
        .unwrap_or_else(|e| panic!("runtime: {e}"));
    let threads_a = runtime
        .run_on_workspace(&ws_id, &def.db_path, 256, |s| s.list_threads(false))
        .unwrap_or_else(|e| panic!("read A: {e}"));
    assert_eq!(threads_a.len(), 1);

    let threads_b = runtime
        .run_on_workspace(&ws_id, &ses_b.db_path, 256, |s| {
            s.set_workspace_enabled(true)?;
            s.create_thread("Session B Thread")?;
            s.list_threads(false)
        })
        .unwrap_or_else(|e| panic!("write B: {e}"));
    assert_eq!(threads_b.len(), 1);
    assert_eq!(threads_b[0].title, "Session B Thread");

    // Existing tab on A still sees only A's thread.
    let threads_a_again = runtime
        .run_on_workspace(&ws_id, &def.db_path, 256, |s| s.list_threads(false))
        .unwrap_or_else(|e| panic!("read A again: {e}"));
    assert_eq!(threads_a_again.len(), 1);
    assert_eq!(threads_a_again[0].title, "Legacy Thread");
}

#[test]
fn r30_retention_72h_default_grace_zero_off_and_protections() {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let ws_id = WorkspaceId::generate().unwrap_or_else(|e| panic!("ws id: {e}"));
    let ws_dir = tmp.path().join(ws_id.as_str());
    fs::create_dir_all(&ws_dir).unwrap_or_else(|e| panic!("mkdir: {e}"));
    let legacy_db = ws_dir.join("context.sqlite");
    seed_legacy_store(&legacy_db, &ws_id, "legacy");

    let hour: i64 = 3_600_000;
    let day: i64 = 24 * hour;
    let (now, clock) = fake_clock(10 * day);
    let mut cat = WorkspaceSessionCatalog::open(&ws_dir, ws_id.clone(), clock.clone())
        .unwrap_or_else(|e| panic!("open cat: {e}"));

    // Advance 10 days, then create B & C and switch to B at day 20.
    // Default's last_active was day 10 (10d idle), but left_active_at_ms is day 20 -> 72h grace applies!
    now.store(20 * day, std::sync::atomic::Ordering::SeqCst);
    let ses_b = cat
        .create_session("B", 20 * day)
        .unwrap_or_else(|e| panic!("create B: {e}"));
    let ses_c = cat
        .create_session("C", 20 * day)
        .unwrap_or_else(|e| panic!("create C: {e}"));
    let ses_pin = cat
        .create_session("Pinned", 20 * day)
        .unwrap_or_else(|e| panic!("create Pinned: {e}"));
    cat.set_session_pinned(&ses_pin.session_id, true)
        .unwrap_or_else(|e| panic!("pin: {e}"));
    cat.select_session(&ses_b.session_id, 20 * day)
        .unwrap_or_else(|e| panic!("select B: {e}"));

    // Right before 72h (day 23 - 1ms): neither Default nor C should be deleted.
    let just_before = 23 * day - 1;
    let rep_before = cat
        .clean_expired_sessions(3, just_before)
        .unwrap_or_else(|e| panic!("clean before: {e}"));
    assert!(rep_before.deleted_sessions.is_empty());

    // Threshold 0 disables auto-clean even far in the future.
    let rep_zero = cat
        .clean_expired_sessions(0, 100 * day)
        .unwrap_or_else(|e| panic!("clean zero: {e}"));
    assert!(rep_zero.deleted_sessions.is_empty());

    // At exactly 72h (day 23): Default and C expire and get deleted; B (selected) and Pinned survive!
    let at_72h = 23 * day;
    let rep_at = cat
        .clean_expired_sessions(3, at_72h)
        .unwrap_or_else(|e| panic!("clean at 72h: {e}"));
    assert!(
        rep_at
            .deleted_sessions
            .contains(&ContextSessionId::default_session())
    );
    assert!(rep_at.deleted_sessions.contains(&ses_c.session_id));
    assert!(!legacy_db.exists());
    // Workspace catalog and remaining sessions directory stay intact!
    assert!(ws_dir.join("session_catalog.sqlite").is_file());
    let remaining = cat.list_sessions().unwrap_or_else(|e| panic!("list: {e}"));
    assert_eq!(remaining.len(), 2);
}

#[test]
fn r30_lease_protection_open_existing_guard_and_retry_after_delete_failure() {
    let tmp = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let ws_id = WorkspaceId::generate().unwrap_or_else(|e| panic!("ws id: {e}"));
    let ws_dir = tmp.path().join(ws_id.as_str());
    fs::create_dir_all(&ws_dir).unwrap_or_else(|e| panic!("mkdir: {e}"));

    let (_, clock) = fake_clock(1_000_000);
    let mut cat = WorkspaceSessionCatalog::open(&ws_dir, ws_id.clone(), clock.clone())
        .unwrap_or_else(|e| panic!("open cat: {e}"));
    let ses_a = cat
        .create_session("A", 1_000_000)
        .unwrap_or_else(|e| panic!("create A: {e}"));
    let ses_b = cat
        .create_session("B", 1_000_000)
        .unwrap_or_else(|e| panic!("create B: {e}"));
    seed_legacy_store(&ses_a.db_path, &ws_id, "session-a-body");
    cat.select_session(&ses_b.session_id, 2_000_000)
        .unwrap_or_else(|e| panic!("select B: {e}"));

    // Hold an external CLI lease on A -> deletion must be rejected as Busy.
    let access = acquire_external_session_access(&ses_a.db_path, &ws_id, "cli_deliver", None)
        .unwrap_or_else(|e| panic!("acquire lease: {e}"));
    let runtime = SharedStateRuntime::new(tmp.path().join("boot2.sock"))
        .unwrap_or_else(|e| panic!("runtime: {e}"));
    let err = runtime
        .delete_context_session(&ws_dir, &ws_id, &ses_a.session_id, true, 3, clock.clone())
        .expect_err("delete must fail while leased");
    assert_eq!(err.code, ContextErrorCode::Busy);
    drop(access);

    // Once lease drops, deletion succeeds and removes A's DB.
    runtime
        .delete_context_session(&ws_dir, &ws_id, &ses_a.session_id, true, 3, clock.clone())
        .unwrap_or_else(|e| panic!("delete A after release: {e}"));
    assert!(!ses_a.db_path.exists());

    // Old helper attempting to open deleted session A must fail and MUST NOT recreate the DB!
    let access_after = acquire_external_session_access(
        &ses_a.db_path,
        &ws_id,
        "cli_capture",
        Some(&ses_a.session_id),
    );
    assert!(access_after.is_err());
    let open_after =
        ContextStore::open_existing(&ses_a.db_path, StoreConfig::for_adapter(ws_id.clone()));
    assert!(open_after.is_err());
    assert!(!ses_a.db_path.exists());

    // Simulate partial delete failure on a third session C and verify clean retry after restart.
    let ses_c = cat
        .create_session("C", 1_000_000)
        .unwrap_or_else(|e| panic!("create C: {e}"));
    seed_legacy_store(&ses_c.db_path, &ws_id, "session-c-body");
    cat.mark_delete_failed(&ses_c.session_id, "simulated lock")
        .unwrap_or_else(|e| panic!("mark failed: {e}"));
    assert_eq!(
        cat.get_session(&ses_c.session_id)
            .unwrap_or_else(|e| panic!("get C: {e}"))
            .lifecycle,
        ContextSessionLifecycle::DeleteFailed
    );
    let rep = runtime
        .clean_expired_context_sessions(&ws_dir, &ws_id, 3, clock)
        .unwrap_or_else(|e| panic!("retry clean: {e}"));
    assert!(rep.deleted_sessions.contains(&ses_c.session_id));
    assert!(!ses_c.db_path.exists());
}
