#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::fs;
use std::sync::{Arc, Barrier};
use std::thread;

use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ContextClock, ContextErrorCode, ContextStore,
    ContextWorker, CreateGrantInput, DEFAULT_GRANT_TTL_MS, EntryKind, EntrySource, GrantScope,
    OperationIdentity, ProviderId, PublishInput, SearchInput, StoreConfig, WorkspaceId,
    delete_workspace_storage, quarantine_corrupt_db, restore_verified_backup,
};

fn base_publish(thread_id: &ct_core::context::ThreadId, body: &str) -> PublishInput {
    PublishInput {
        thread_id: thread_id.clone(),
        kind: EntryKind::Implementation,
        body: body.to_string(),
        title: None,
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
    }
}

#[test]
fn two_connections_barrier_cas_supersede_has_exact_one_winner() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("ws_race").join("context.sqlite");
    let ws_id = WorkspaceId::parse("ws_race_01").expect("ws");

    let mut init_store =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let thread = init_store.create_thread("Concurrent").expect("thread");
    let human = Actor::human("User");
    let v1 = init_store
        .publish(
            &human,
            &OperationIdentity::mint_manual().expect("op"),
            base_publish(&thread.id, "v1 base"),
        )
        .expect("v1");
    drop(init_store);

    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for idx in 0..2 {
        let b = Arc::clone(&barrier);
        let path = db_path.clone();
        let ws = ws_id.clone();
        let tid = thread.id.clone();
        let target = v1.entry_ref.clone();
        handles.push(thread::spawn(move || {
            let mut store = ContextStore::open(&path, StoreConfig::for_adapter(ws)).expect("open");
            let actor = Actor::human(format!("Writer-{idx}"));
            let mut input = base_publish(&tid, &format!("v2 from writer {idx}"));
            input.supersedes = Some(target);
            b.wait();
            store.publish(
                &actor,
                &OperationIdentity::mint_manual().expect("op"),
                input,
            )
        }));
    }

    let mut winners = 0usize;
    let mut stale_losers = 0usize;
    for h in handles {
        match h.join().expect("join") {
            Ok(rec) => {
                assert_eq!(rec.entry_ref.version, 2);
                winners += 1;
            }
            Err(err) => {
                assert_eq!(err.code, ContextErrorCode::StaleVersion);
                stale_losers += 1;
            }
        }
    }
    assert_eq!(winners, 1);
    assert_eq!(stale_losers, 1);

    let check_store = ContextStore::open(&db_path, StoreConfig::for_adapter(ws_id)).expect("open");
    check_store.verify_integrity().expect("integrity ok");
    let s = check_store
        .search(&human, &thread.id, SearchInput::default())
        .expect("search");
    assert_eq!(s.items.len(), 1);
    assert_eq!(s.items[0].entry_ref.version, 2);
}

#[test]
fn backup_verified_restore_rotates_epoch_and_revokes_grants() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("ws_bkp").join("context.sqlite");
    let backup_path = tmp.path().join("backups").join("snap.sqlite");
    let ws_id = WorkspaceId::parse("ws_bkp_01").expect("ws");
    let clock = ContextClock::fake(1_798_761_600_000);

    let mut cfg = StoreConfig::for_app(ws_id.clone());
    cfg.clock = clock.clone();
    let mut store = ContextStore::open(&db_path, cfg.clone()).expect("open");
    let thread = store.create_thread("Backup Thread").expect("thread");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: thread.id.clone(),
            principal: "codex-01".to_string(),
            instance_id: AgentInstanceId::generate().expect("i"),
            connection_id: ConnectionId::generate().expect("c"),
            conversation_key: None,
            scope: GrantScope::read_write_all(),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");
    let old_state = store.workspace_state().expect("state");
    store.backup_to(&backup_path).expect("online backup");
    drop(store);

    let new_epoch = restore_verified_backup(&backup_path, &db_path, &ws_id, clock.now_ms() + 1000)
        .expect("restore");
    assert_ne!(new_epoch, old_state.store_epoch);

    let restored = ContextStore::open(&db_path, cfg).expect("reopen");
    let new_state = restored.workspace_state().expect("state");
    assert_eq!(new_state.store_epoch, new_epoch);
    assert!(new_state.policy_epoch > old_state.policy_epoch);
    assert!(restored.list_active_grants().expect("grants").is_empty());

    let actor = Actor::bound_agent(
        grant.id,
        "codex-01",
        "Codex 01",
        Some(ProviderId::parse("codex").expect("p")),
        grant.connection_id,
        None,
        EntrySource::Tool,
    );
    let err = restored.search(&actor, &thread.id, SearchInput::default());
    assert_eq!(err.err().map(|e| e.code), Some(ContextErrorCode::Denied));
}

#[test]
fn corrupt_db_quarantine_export_and_workspace_deletion() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let ws_dir = tmp.path().join("ws_corrupt");
    let db_path = ws_dir.join("context.sqlite");
    let ws_id = WorkspaceId::parse("ws_corrupt_01").expect("ws");

    let mut store =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let thread = store.create_thread("Export").expect("thread");
    let human = Actor::human("User");
    store
        .publish(
            &human,
            &OperationIdentity::mint_manual().expect("op"),
            base_publish(&thread.id, "Clean snapshot body"),
        )
        .expect("pub");

    let md_path = tmp.path().join("exports").join("thread.md");
    let exp = store
        .export_thread_markdown(&human, &thread.id, &md_path)
        .expect("export");
    assert_eq!(exp.entry_count, 1);
    assert!(
        fs::read_to_string(&md_path)
            .expect("read")
            .contains("Clean snapshot body")
    );

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let dir_mode = fs::metadata(&ws_dir).expect("meta").permissions().mode() & 0o777;
        let file_mode = fs::metadata(&db_path).expect("meta").permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700);
        assert_eq!(file_mode, 0o600);
    }
    drop(store);

    fs::write(&db_path, b"not a valid sqlite database file").expect("corrupt write");
    let open_err = ContextStore::open(&db_path, StoreConfig::for_app(ws_id));
    assert_eq!(
        open_err.err().map(|e| e.code),
        Some(ContextErrorCode::Incompatible)
    );
    let quarantined = quarantine_corrupt_db(&db_path).expect("quarantine");
    assert!(quarantined.exists());
    assert!(!db_path.exists());

    delete_workspace_storage(&ws_dir).expect("wipe");
    assert!(!ws_dir.exists());
}

#[test]
fn bounded_worker_executes_cancels_and_enforces_backpressure() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("ws_worker").join("context.sqlite");
    let ws_id = WorkspaceId::parse("ws_worker_01").expect("ws");
    let mut worker = ContextWorker::spawn(db_path, StoreConfig::for_app(ws_id)).expect("spawn");

    let rx = worker
        .try_submit(256, |store| store.create_thread("Worker Thread"))
        .expect("submit");
    let thr = rx.recv().expect("recv").expect("thread");
    assert_eq!(thr.title, "Worker Thread");

    let too_big = worker.try_submit(3 * 1024 * 1024, |store| store.list_threads(false));
    assert_eq!(too_big.err().map(|e| e.code), Some(ContextErrorCode::Busy));

    let next_gen = worker.cancel_pending();
    assert!(next_gen > 1);
    worker.shutdown();
}
