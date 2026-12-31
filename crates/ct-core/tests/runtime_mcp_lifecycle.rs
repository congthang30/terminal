#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::config_types::SavedContextState;
use ct_core::context::{
    ContextStore, ProviderId, RuntimeConfig, SharedStateRuntime, StoreConfig, WorkspaceId,
};
use tempfile::tempdir;

#[test]
fn m2_mcp_off_blocks_ipc_pairing_and_managed_pane_auth() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");

    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("store");
    let thr = store.create_thread("General").expect("thread");
    drop(store);

    let rt = SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: false })
        .expect("rt");
    assert!(!rt.is_mcp_enabled());
    assert!(!rt.is_ipc_running());

    rt.enable_workspace(&ws, &db)
        .expect("runtime workspace enable must succeed with MCP OFF");
    assert!(!rt.is_ipc_running(), "enable_workspace must not start IPC");

    assert!(
        rt.ensure_ipc_started().is_err(),
        "ensure_ipc_started must fail when MCP is OFF"
    );
    assert!(!rt.is_ipc_running());

    assert!(
        rt.open_pairing_window().is_err(),
        "open_pairing_window must fail when MCP is OFF"
    );
    assert!(!rt.is_ipc_running());

    let managed = rt.register_managed_pane(
        "ws:pane-1".into(),
        std::process::id(),
        ProviderId::parse("codex").ok(),
        true,
        Some((&ws, &db, &thr.id, "Codex".into())),
    );
    assert!(
        managed.is_err(),
        "authorized managed pane registration must refuse to start IPC when MCP is OFF"
    );
    assert!(!rt.is_ipc_running());
}

#[test]
fn m2_mcp_disable_closes_pairing_and_cleans_up_connections() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");

    let rt =
        SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: true }).expect("rt");
    rt.enable_workspace(&ws, &db).expect("enable");
    assert!(rt.is_ipc_running());

    rt.open_pairing_window().expect("open pairing");
    assert!(rt.is_pairing_window_open());

    rt.set_mcp_enabled(false).expect("disable mcp");
    assert!(!rt.is_mcp_enabled());
    assert!(!rt.is_ipc_running());
    assert!(!rt.is_pairing_window_open());
    assert!(rt.list_pending_pairs().is_empty());

    // Rapid toggle race check
    for state in [true, false, true, false] {
        rt.set_mcp_enabled(state).expect("toggle");
        assert_eq!(rt.is_mcp_enabled(), state);
        assert_eq!(rt.is_ipc_running(), state);
    }
}

#[test]
fn m2_saved_context_state_defaults_mcp_off_and_roundtrips() {
    let legacy: SavedContextState = toml::from_str("isEnabled = true\n").expect("legacy");
    assert!(legacy.is_enabled);
    assert!(!legacy.mcp_enabled);

    let mut enabled = SavedContextState {
        is_enabled: true,
        mcp_enabled: true,
        ..SavedContextState::default()
    };
    let encoded = toml::to_string(&enabled).expect("encode");
    let decoded: SavedContextState = toml::from_str(&encoded).expect("decode");
    assert!(decoded.mcp_enabled);
    enabled.mcp_enabled = false;
    assert!(!enabled.mcp_enabled);
}

#[test]
fn m8_p1_04_concurrent_mcp_off_and_ensure_ipc_leaves_ipc_stopped() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let rt = std::sync::Arc::new(
        SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: true }).expect("rt"),
    );
    let rt_a = std::sync::Arc::clone(&rt);
    let rt_b = std::sync::Arc::clone(&rt);
    let t1 = std::thread::spawn(move || {
        for _ in 0..20 {
            drop(rt_a.ensure_ipc_started());
        }
    });
    let t2 = std::thread::spawn(move || {
        for _ in 0..20 {
            drop(rt_b.set_mcp_enabled(false));
        }
    });
    t1.join().expect("t1");
    t2.join().expect("t2");
    rt.set_mcp_enabled(false).expect("final off");
    assert!(!rt.is_mcp_enabled());
    assert!(!rt.is_ipc_running(), "MCP OFF must guarantee IPC stopped");
}

#[test]
fn m8_p1_05_per_workspace_mcp_disable_preserves_other_workspace_ipc_and_grants() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let db_a = dir.path().join("ws_a.sqlite");
    let db_b = dir.path().join("ws_b.sqlite");
    let ws_a = WorkspaceId::generate().expect("ws a");
    let ws_b = WorkspaceId::generate().expect("ws b");

    let mut sa = ContextStore::open(&db_a, StoreConfig::for_app(ws_a.clone())).expect("sa");
    sa.set_workspace_enabled(true).expect("ea");
    let thr_a = sa.create_thread("A").expect("ta");
    drop(sa);

    let mut sb = ContextStore::open(&db_b, StoreConfig::for_app(ws_b.clone())).expect("sb");
    sb.set_workspace_enabled(true).expect("eb");
    let thr_b = sb.create_thread("B").expect("tb");
    drop(sb);

    let rt = SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: false })
        .expect("rt");
    rt.enable_workspace(&ws_a, &db_a).expect("en a");
    rt.enable_workspace(&ws_b, &db_b).expect("en b");
    rt.set_workspace_mcp_enabled(&ws_a, Some(&db_a), true)
        .expect("mcp a on");
    rt.set_workspace_mcp_enabled(&ws_b, Some(&db_b), true)
        .expect("mcp b on");
    assert!(rt.is_ipc_running());

    let (_, gid_a) = rt
        .register_managed_pane_cas(
            "a:p1".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_a, &db_a, &thr_a.id, "Codex A".into())),
            None,
        )
        .expect("bind a");
    let (_, gid_b) = rt
        .register_managed_pane_cas(
            "b:p1".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_b, &db_b, &thr_b.id, "Codex B".into())),
            None,
        )
        .expect("bind b");
    let (gid_a, gid_b) = (gid_a.expect("ga"), gid_b.expect("gb"));

    // Disable MCP on workspace B ONLY -> B's grant revoked, A's grant & IPC stay alive!
    rt.set_workspace_mcp_enabled(&ws_b, Some(&db_b), false)
        .expect("mcp b off");
    assert!(rt.is_workspace_mcp_enabled(&ws_a));
    assert!(!rt.is_workspace_mcp_enabled(&ws_b));
    assert!(rt.is_ipc_running(), "workspace A still needs IPC");

    let a_active = rt
        .run_on_workspace(&ws_a, &db_a, 256, move |s| {
            Ok(s.list_active_grants()?.iter().any(|g| g.id == gid_a))
        })
        .expect("check a");
    let b_active = rt
        .run_on_workspace(&ws_b, &db_b, 256, move |s| {
            Ok(s.list_active_grants()?.iter().any(|g| g.id == gid_b))
        })
        .expect("check b");
    assert!(a_active, "workspace A grant must remain active");
    assert!(!b_active, "workspace B grant must be durably revoked");

    // M9-01 (Codex reproducer): issuing a NEW managed grant for workspace B while B is OFF
    // and A is ON MUST BE DENIED and active grants for B must remain 0!
    let new_b = rt.register_managed_pane_cas(
        "b:p2".into(),
        std::process::id(),
        ProviderId::parse("codex").ok(),
        true,
        Some((&ws_b, &db_b, &thr_b.id, "Codex B2".into())),
        None,
    );
    assert!(
        new_b.is_err(),
        "workspace B with MCP OFF must NOT be issued a new managed grant while A is ON"
    );
    let b_count = rt
        .run_on_workspace(&ws_b, &db_b, 256, |s| Ok(s.list_active_grants()?.len()))
        .expect("count b");
    assert_eq!(b_count, 0, "workspace B must still have 0 active grants");
}

#[test]
fn m10_03_concurrent_grant_issuance_vs_workspace_disable_never_leaves_active_grant() {
    use std::sync::{Arc, Barrier};
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let (db_a, db_b) = (dir.path().join("a.sqlite"), dir.path().join("b.sqlite"));
    let (ws_a, ws_b) = (
        WorkspaceId::generate().expect("a"),
        WorkspaceId::generate().expect("b"),
    );
    let init_ws = |db: &std::path::Path, ws: &WorkspaceId, title: &str| {
        let mut s = ContextStore::open(db, StoreConfig::for_app(ws.clone())).expect("s");
        s.set_workspace_enabled(true).expect("en");
        s.create_thread(title).expect("thr").id
    };
    let (thr_a, thr_b) = (init_ws(&db_a, &ws_a, "A"), init_ws(&db_b, &ws_b, "B"));

    let rt = Arc::new(
        SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: false })
            .expect("rt"),
    );
    rt.enable_workspace(&ws_a, &db_a).expect("ea");
    rt.enable_workspace(&ws_b, &db_b).expect("eb");
    rt.set_workspace_mcp_enabled(&ws_a, Some(&db_a), true)
        .expect("a on");
    let (_, gid_a) = rt
        .register_managed_pane_cas(
            "a:p1".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws_a, &db_a, &thr_a, "Codex A".into())),
            None,
        )
        .expect("bind a");
    let gid_a = gid_a.expect("ga");

    for round in 0..12 {
        rt.set_workspace_mcp_enabled(&ws_b, Some(&db_b), true)
            .expect("b on");
        let barrier = Arc::new(Barrier::new(2));
        let (rt1, rt2) = (Arc::clone(&rt), Arc::clone(&rt));
        let (b1, b2) = (Arc::clone(&barrier), Arc::clone(&barrier));
        let (ws1, db1, tid1) = (ws_b.clone(), db_b.clone(), thr_b.clone());
        let (ws2, db2) = (ws_b.clone(), db_b.clone());

        let t_issue = std::thread::spawn(move || {
            b1.wait();
            let res = rt1.register_managed_pane_cas(
                format!("b:race-{round}"),
                std::process::id(),
                ProviderId::parse("codex").ok(),
                true,
                Some((&ws1, &db1, &tid1, "Codex B".into())),
                None,
            );
            drop(res);
        });
        let t_disable = std::thread::spawn(move || {
            b2.wait();
            rt2.set_workspace_mcp_enabled(&ws2, Some(&db2), false)
                .expect("off");
        });
        t_issue.join().expect("join");
        t_disable.join().expect("join");
        assert!(!rt.is_workspace_mcp_enabled(&ws_b));
        let b_active = rt
            .run_on_workspace(&ws_b, &db_b, 256, |s| Ok(s.list_active_grants()?.len()))
            .expect("count b");
        assert_eq!(b_active, 0, "round {round}: workspace B leaked grant");
    }
    let a_still = rt
        .run_on_workspace(&ws_a, &db_a, 256, move |s| {
            Ok(s.list_active_grants()?.iter().any(|g| g.id == gid_a))
        })
        .expect("check a");
    assert!(a_still, "workspace A grant must remain intact");
}
