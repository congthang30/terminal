#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    ContextStore, ProviderId, RuntimeConfig, SharedStateRuntime, StoreConfig, ThreadId, WorkspaceId,
};
use tempfile::tempdir;

fn init_ws(db: &std::path::Path, title: &str) -> (WorkspaceId, ThreadId) {
    let ws = WorkspaceId::generate().expect("ws");
    let mut s = ContextStore::open(db, StoreConfig::for_app(ws.clone())).expect("open");
    s.set_workspace_enabled(true).expect("enable");
    let tid = s.create_thread(title).expect("thr").id;
    (ws, tid)
}

fn active_grants(
    rt: &SharedStateRuntime,
    ws: &WorkspaceId,
    db: &std::path::Path,
) -> Vec<ct_core::context::GrantId> {
    rt.run_on_workspace(ws, db, 256, |s| {
        Ok(s.list_active_grants()?.into_iter().map(|g| g.id).collect())
    })
    .expect("list grants")
}

#[test]
fn m13_01_workspace_a_outage_never_blocks_workspace_b_and_recovers_independently() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let (db_a, bak_a) = (dir.path().join("a.sqlite"), dir.path().join("a.saved"));
    let (db_b, bak_b) = (dir.path().join("b.sqlite"), dir.path().join("b.saved"));
    let (ws_a, tid_a) = init_ws(&db_a, "A");
    let (ws_b, tid_b) = init_ws(&db_b, "B");

    let rt =
        SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: true }).expect("rt");
    rt.enable_workspace(&ws_a, &db_a).expect("ea");
    rt.enable_workspace(&ws_b, &db_b).expect("eb");

    // 1. Bind pane A, then simulate DB A outage and close pane A -> pending_revocations = 1
    let (gen_a, gid_a) = rt
        .register_managed_pane_cas(
            "a:p1".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_a, &db_a, &tid_a, "Codex A".into())),
            None,
        )
        .expect("bind a");
    let gid_a = gid_a.expect("ga");
    rt.shutdown();
    std::fs::rename(&db_a, &bak_a).expect("mv a");
    std::fs::create_dir(&db_a).expect("block a");
    assert!(!rt.unregister_managed_pane_cas("a:p1", Some(gen_a.0)));
    assert_eq!(rt.pending_revocation_count(), 1);

    // 2. While A is DOWN, B registration MUST succeed (Codex M12 reproducer!)
    let (gen_b1, gid_b1) = rt
        .register_managed_pane_cas(
            "b:p1".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "Codex B1".into())),
            None,
        )
        .expect("B registration must succeed despite A outage");
    let gid_b1 = gid_b1.expect("gb1");
    assert_eq!(active_grants(&rt, &ws_b, &db_b), vec![gid_b1.clone()]);
    assert_eq!(rt.pending_revocation_count(), 1, "A pending must remain");

    // 3. While A is DOWN, B replacement MUST succeed
    let (gen_b2, gid_b2) = rt
        .register_managed_pane_cas(
            "b:p1".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "Codex B2".into())),
            Some(gen_b1.0),
        )
        .expect("B replacement must succeed despite A outage");
    let gid_b2 = gid_b2.expect("gb2");
    assert_eq!(active_grants(&rt, &ws_b, &db_b), vec![gid_b2.clone()]);

    // 4. While A is DOWN, B unregister MUST succeed
    assert!(rt.unregister_managed_pane_cas("b:p1", Some(gen_b2.0)));
    assert!(active_grants(&rt, &ws_b, &db_b).is_empty());
    assert_eq!(rt.pending_revocation_count(), 1, "A pending still queued");

    // 5. Dual outage (A and B both down), then B recovers first, then A recovers
    let (gen_b3, gid_b3) = rt
        .register_managed_pane_cas(
            "b:p2".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "Codex B3".into())),
            None,
        )
        .expect("bind b3");
    let _ = gid_b3.expect("gb3");
    rt.shutdown();
    std::fs::rename(&db_b, &bak_b).expect("mv b");
    std::fs::create_dir(&db_b).expect("block b");
    assert!(!rt.unregister_managed_pane_cas("b:p2", Some(gen_b3.0)));
    assert_eq!(rt.pending_revocation_count(), 2);

    // Recover B ONLY -> B reconciled, A remains pending
    std::fs::remove_dir(&db_b).expect("unblock b");
    std::fs::rename(&bak_b, &db_b).expect("restore b");
    assert!(rt.reconcile_pending_revocations().is_err());
    assert_eq!(rt.pending_revocation_count(), 1);
    assert!(active_grants(&rt, &ws_b, &db_b).is_empty());

    // Bind fresh B grant before A recovers, then recover A -> A revoked, fresh B stays ACTIVE!
    let (_, gid_b_live) = rt
        .register_managed_pane_cas(
            "b:live".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "Codex B Live".into())),
            None,
        )
        .expect("bind b live");
    let gid_b_live = gid_b_live.expect("gb live");
    std::fs::remove_dir(&db_a).expect("unblock a");
    std::fs::rename(&bak_a, &db_a).expect("restore a");
    assert!(!rt.unregister_managed_pane_cas("a:p1", Some(gen_a.0)));
    assert!(rt.unregister_managed_pane_cas("a:p1", None));
    assert_eq!(rt.pending_revocation_count(), 0);
    assert!(
        !active_grants(&rt, &ws_a, &db_a).contains(&gid_a),
        "A's original grant must be revoked after recovery"
    );
    assert_eq!(
        active_grants(&rt, &ws_b, &db_b),
        vec![gid_b_live],
        "B's live grant must remain active after A recovery"
    );

    // 6. Same pane genuinely switching from A to B while A is down MUST roll back B's grant
    //    AND subsequent retries (both CAS & None) MUST keep failing until A recovers (M14-01)!
    let (gen_move, gid_move_a) = rt
        .register_managed_pane_cas(
            "shared:pane".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_a, &db_a, &tid_a, "Move A".into())),
            None,
        )
        .expect("bind shared on A");
    let gid_move_a = gid_move_a.expect("gma");
    rt.shutdown();
    std::fs::rename(&db_a, &bak_a).expect("mv a2");
    std::fs::create_dir(&db_a).expect("block a2");

    // Attempt 1 (CAS): rollback
    assert!(
        rt.register_managed_pane_cas(
            "shared:pane".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "Move B1".into())),
            Some(gen_move.0),
        )
        .is_err()
    );
    assert_eq!(rt.pending_revocation_count(), 1);
    assert_eq!(active_grants(&rt, &ws_b, &db_b).len(), 1);

    // Attempt 2 (current CAS gen) & Attempt 3 (None) while A is STILL down -> MUST fail & not leak B grant!
    let cur_gen = rt.pane_generation("shared:pane");
    assert!(
        rt.register_managed_pane_cas(
            "shared:pane".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "Move B2".into())),
            Some(cur_gen),
        )
        .is_err(),
        "retry #2 with current CAS gen must fail while prior A grant is unrevoked"
    );
    assert!(
        rt.register_managed_pane_cas(
            "shared:pane".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "Move B3".into())),
            None,
        )
        .is_err(),
        "retry #3 with None gen must fail while prior A grant is unrevoked"
    );
    assert_eq!(rt.pending_revocation_count(), 1);
    assert_eq!(
        active_grants(&rt, &ws_b, &db_b).len(),
        1,
        "only b:live may remain active in B while shared:pane retries fail"
    );

    // Independent pane on B STILL registers cleanly during shared:pane's outage!
    let (_, gid_b_ind) = rt
        .register_managed_pane_cas(
            "b:indep".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "B Indep".into())),
            None,
        )
        .expect("independent pane on B must succeed");
    assert!(gid_b_ind.is_some());

    // Restore A -> retry shared:pane on B now succeeds, revokes prior A grant, leaves exactly 1 new grant for shared:pane!
    std::fs::remove_dir(&db_a).expect("unblock a2");
    std::fs::rename(&bak_a, &db_a).expect("restore a2");
    let (_, gid_move_b) = rt
        .register_managed_pane_cas(
            "shared:pane".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &tid_b, "Move B Ok".into())),
            Some(rt.pane_generation("shared:pane")),
        )
        .expect("shared:pane retry must succeed after A recovers");
    let gid_move_b = gid_move_b.expect("gmb");
    assert_eq!(rt.pending_revocation_count(), 0);
    assert!(
        !active_grants(&rt, &ws_a, &db_a).contains(&gid_move_a),
        "prior grant on A must be revoked on successful retry"
    );
    assert!(
        active_grants(&rt, &ws_b, &db_b).contains(&gid_move_b),
        "new grant for shared:pane on B must be active"
    );
    assert_eq!(active_grants(&rt, &ws_b, &db_b).len(), 3);
}
