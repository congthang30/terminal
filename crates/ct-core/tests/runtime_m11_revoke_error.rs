#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    ContextStore, ProviderId, RuntimeConfig, SharedStateRuntime, StoreConfig, WorkspaceId,
};
use tempfile::tempdir;

#[test]
fn m11_04_unregister_managed_pane_returns_false_when_sqlite_revoke_fails() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");

    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("store");
    store.set_workspace_enabled(true).expect("enable");
    let thr = store.create_thread("Revoke").expect("thr");
    drop(store);

    let rt =
        SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: true }).expect("rt");
    rt.enable_workspace(&ws, &db).expect("enable");
    let (pane_gen, gid) = rt
        .register_managed_pane_cas(
            "ws:pane-fail".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws, &db, &thr.id, "Codex".into())),
            None,
        )
        .expect("bind");
    assert!(gid.is_some());

    // Shut down workspace worker without clearing registry, then block DB path with a directory
    rt.shutdown();
    std::fs::remove_file(&db).expect("rm db");
    std::fs::create_dir(&db).expect("dir blocking db");

    // M11-04: MUST NOT silently return true when durable SQLite revocation fails!
    let ok = rt.unregister_managed_pane_cas("ws:pane-fail", Some(pane_gen.0));
    assert!(
        !ok,
        "unregister_managed_pane_cas must return false when durable SQLite revocation fails"
    );
}
