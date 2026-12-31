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
