#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::sync::{Arc, Barrier};

use ct_core::context::{
    Actor, ContextErrorCode, ContextStore, EntryKind, OperationIdentity, ProviderId, PublishInput,
    SharedStateRuntime, StoreConfig, WorkspaceId,
};

#[test]
fn p0_01_cas_generation_fencing_rollback_and_concurrent_rebind_leave_zero_orphans() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_cas").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_p0_01_cas").expect("ws");
    let host = Arc::new(SharedStateRuntime::new(sock).expect("host"));
    host.enable_workspace(&ws, &db).expect("enable");

    let (tid_a, tid_b, tid_archived) = host
        .run_on_workspace(&ws, &db, 512, |s| {
            let a = s.create_thread("Thread A")?;
            let b = s.create_thread("Thread B")?;
            let arch = s.create_thread("Archived Thread")?;
            s.archive_thread(&arch.id)?;
            Ok((a.id, b.id, arch.id))
        })
        .expect("threads");

    // 1. Initial register with CAS expected_generation = 0 -> gen 1.
    let (gen1, gid1) = host
        .register_managed_pane_cas(
            "pane-cas".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            Some((&ws, &db, &tid_a, "Codex 01".into())),
            Some(0),
        )
        .expect("reg gen 1");
    assert_eq!(gen1.0, 1);
    let gid1 = gid1.expect("gid1");

    // 2. Stale callback with expected_generation = 0 must be rejected without mutating gen 1!
    let stale_err = host
        .register_managed_pane_cas(
            "pane-cas".into(),
            std::process::id(),
            Some(ProviderId::parse("claude").expect("claude")),
            true,
            Some((&ws, &db, &tid_b, "Stale".into())),
            Some(0),
        )
        .expect_err("stale CAS must fail");
    assert_eq!(stale_err.code, ContextErrorCode::Conflict);
    assert_eq!(host.pane_generation("pane-cas"), 1);

    // 3. Grant creation failure (archived thread) rolls back cleanly: old grant stays intact, 0 orphans.
    let fail_err = host
        .register_managed_pane_cas(
            "pane-cas".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            Some((&ws, &db, &tid_archived, "Bad Target".into())),
            Some(1),
        )
        .expect_err("archived target must fail");
    assert_eq!(fail_err.code, ContextErrorCode::Denied);
    assert_eq!(host.pane_generation("pane-cas"), 1);
    let active_after_fail = host
        .run_on_workspace(&ws, &db, 256, |s| s.list_active_grants())
        .expect("grants");
    assert_eq!(active_after_fail.len(), 1);
    assert_eq!(active_after_fail[0].id, gid1);

    // 4. Rebind gen 1 -> gen 2; stale close callback for gen 1 MUST NOT revoke gen 2!
    let (gen2, gid2) = host
        .register_managed_pane_cas(
            "pane-cas".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            Some((&ws, &db, &tid_b, "Codex 01".into())),
            Some(1),
        )
        .expect("reg gen 2");
    assert_eq!(gen2.0, 2);
    let gid2 = gid2.expect("gid2");
    assert!(
        !host.unregister_managed_pane_cas("pane-cas", Some(1)),
        "stale gen 1 close must not revoke gen 2"
    );
    let active_after_stale_close = host
        .run_on_workspace(&ws, &db, 256, |s| s.list_active_grants())
        .expect("grants");
    assert_eq!(active_after_stale_close.len(), 1);
    assert_eq!(active_after_stale_close[0].id, gid2);

    // 5. Pane close during in-flight registration: unregister bumps gen -> gen 3, stale reg(2) fails!
    assert!(host.unregister_managed_pane_cas("pane-cas", Some(2)));
    assert_eq!(host.pane_generation("pane-cas"), 3);
    let post_close = host
        .register_managed_pane_cas(
            "pane-cas".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            Some((&ws, &db, &tid_a, "Late".into())),
            Some(2),
        )
        .expect_err("registration from before close must be fenced");
    assert_eq!(post_close.code, ContextErrorCode::Conflict);

    // 6. Concurrent rebind from 6 threads on same pane -> exactly 1 active grant, 0 orphans!
    let barrier = Arc::new(Barrier::new(6));
    let mut handles = Vec::new();
    for idx in 0..6u8 {
        let h = Arc::clone(&host);
        let b = Arc::clone(&barrier);
        let ws_c = ws.clone();
        let db_c = db.clone();
        let tid_c = if idx % 2 == 0 {
            tid_a.clone()
        } else {
            tid_b.clone()
        };
        handles.push(std::thread::spawn(move || {
            b.wait();
            h.register_managed_pane(
                "pane-race".into(),
                std::process::id(),
                Some(ProviderId::parse("codex").expect("codex")),
                true,
                Some((&ws_c, &db_c, &tid_c, format!("Worker {idx}"))),
            )
            .expect("concurrent register");
        }));
    }
    for handle in handles {
        handle.join().expect("join");
    }
    let active_after_race = host
        .run_on_workspace(&ws, &db, 256, |s| s.list_active_grants())
        .expect("grants");
    assert_eq!(
        active_after_race.len(),
        1,
        "concurrent rebinds on one pane must leave exactly 1 active grant"
    );

    // Duplicate unregister is idempotent and leaves 0 active grants.
    host.unregister_managed_pane("pane-race");
    host.unregister_managed_pane("pane-race");
    let final_grants = host
        .run_on_workspace(&ws, &db, 256, |s| s.list_active_grants())
        .expect("grants");
    assert!(final_grants.is_empty());

    host.shutdown();
}

#[test]
fn p0_01_cross_workspace_rebind_and_revoke_during_rebind_leave_zero_orphans() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db_a = tmp.path().join("ws_a").join("context.sqlite");
    let db_b = tmp.path().join("ws_b").join("context.sqlite");
    let ws_a = WorkspaceId::parse("ws_p0_01_xa").expect("ws_a");
    let ws_b = WorkspaceId::parse("ws_p0_01_xb").expect("ws_b");
    let host = SharedStateRuntime::new(sock).expect("host");
    host.enable_workspace(&ws_a, &db_a).expect("en a");
    host.enable_workspace(&ws_b, &db_b).expect("en b");

    let tid_a = host
        .run_on_workspace(&ws_a, &db_a, 256, |s| s.create_thread("WS A"))
        .expect("ta")
        .id;
    let tid_b = host
        .run_on_workspace(&ws_b, &db_b, 256, |s| s.create_thread("WS B"))
        .expect("tb")
        .id;

    // Bind pane-x to WS A, then rebind SAME pane-x to WS B -> WS A grant must be revoked!
    let _ = host
        .register_managed_pane(
            "pane-x".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            Some((&ws_a, &db_a, &tid_a, "Codex A".into())),
        )
        .expect("reg ws a");
    let gid_b = host
        .register_managed_pane(
            "pane-x".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            Some((&ws_b, &db_b, &tid_b, "Codex B".into())),
        )
        .expect("reg ws b")
        .expect("gid b");

    let grants_a = host
        .run_on_workspace(&ws_a, &db_a, 256, |s| s.list_active_grants())
        .expect("ga");
    assert!(grants_a.is_empty(), "prior WS A grant must be revoked");

    // Revoke gid_b explicitly, then rebind same thread -> new grant works, old stays revoked.
    assert!(host.revoke_grant(&ws_b, &db_b, &gid_b).expect("revoke b"));
    let _ = host
        .register_managed_pane(
            "pane-x".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            Some((&ws_b, &db_b, &tid_b, "Codex B2".into())),
        )
        .expect("rebind same thread");

    // Replacing with unauthenticated managed pane must also revoke prior SQLite grant!
    let none_gid = host
        .register_managed_pane(
            "pane-x".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            None,
        )
        .expect("rebind none");
    assert!(none_gid.is_none());

    let store_b = ContextStore::open(&db_b, StoreConfig::for_app(ws_b)).expect("open b");
    assert!(store_b.list_active_grants().expect("list b").is_empty());

    // Confirm entry publish works after re-enabling human actor (sanity check).
    let mut store_a = ContextStore::open(&db_a, StoreConfig::for_app(ws_a)).expect("open a");
    let rec = store_a
        .publish(
            &Actor::human("User"),
            &OperationIdentity::mint_manual().expect("op"),
            PublishInput {
                thread_id: tid_a,
                kind: EntryKind::Requirement,
                body: "Sanity check entry.".into(),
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
            },
        )
        .expect("publish");
    assert_eq!(rec.entry_ref.version, 1);

    host.shutdown();
}
