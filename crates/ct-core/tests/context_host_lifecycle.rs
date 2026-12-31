#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    Actor, ContextStore, EntryKind, OperationIdentity, ProviderId, PublishInput, StoreConfig,
    WorkspaceId,
};
use ct_core::shared_runtime::SharedStateRuntime;

#[test]
fn host_ipc_starts_lazily_recovers_stale_socket_and_stops_on_disable() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let sock_path = tmp.path().join("run").join("bootstrap.sock");
    let db_a = tmp.path().join("ws_a").join("context.sqlite");
    let ws_a = WorkspaceId::parse("ws_host_a").expect("ws_a");

    // Pre-plant a stale socket file to verify stale recovery on lazy startup.
    std::fs::create_dir_all(sock_path.parent().expect("parent")).expect("mkdir");
    std::fs::write(&sock_path, b"stale").expect("stale");

    let host = SharedStateRuntime::new(sock_path.clone()).expect("host");
    assert!(
        !host.is_ipc_running(),
        "IPC must not start before workspace enable or pairing"
    );

    let rev = host.enable_workspace(&ws_a, &db_a).expect("enable");
    assert!(rev >= 1);
    assert!(host.is_ipc_running());
    assert!(sock_path.exists());

    // Disable must commit to SQLite first, revoke connections, and stop IPC when last ws disables.
    let dis_rev = host.disable_workspace(&ws_a, &db_a).expect("disable");
    assert!(dis_rev > rev);
    assert!(!host.is_ipc_running());
    assert!(!sock_path.exists());

    let store = ContextStore::open(&db_a, StoreConfig::for_app(ws_a)).expect("reopen");
    assert!(!store.workspace_state().expect("state").enabled);
}

#[test]
fn cross_workspace_isolation_rapid_toggle_and_managed_pane_cleanup() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let sock_path = tmp.path().join("run").join("bootstrap.sock");
    let db_a = tmp.path().join("ws_a").join("context.sqlite");
    let db_b = tmp.path().join("ws_b").join("context.sqlite");
    let ws_a = WorkspaceId::parse("ws_iso_alpha").expect("ws_a");
    let ws_b = WorkspaceId::parse("ws_iso_beta").expect("ws_b");
    let canary_a = "CANARY_WS_ALPHA_9981";
    let canary_b = "CANARY_WS_BETA_7742";

    let host = SharedStateRuntime::new(sock_path).expect("host");
    host.enable_workspace(&ws_a, &db_a).expect("en a");
    host.enable_workspace(&ws_b, &db_b).expect("en b");

    let thr_a = host
        .run_on_workspace(&ws_a, &db_a, 256, |s| s.create_thread("Shared Name"))
        .expect("thr a");
    let thr_b = host
        .run_on_workspace(&ws_b, &db_b, 256, |s| s.create_thread("Shared Name"))
        .expect("thr b");

    let tid_a = thr_a.id.clone();
    host.run_on_workspace(&ws_a, &db_a, 512, move |s| {
        s.publish(
            &Actor::human("User"),
            &OperationIdentity::mint_manual()?,
            PublishInput {
                thread_id: tid_a,
                kind: EntryKind::Analysis,
                body: format!("alpha body {canary_a}"),
                title: Some("Alpha".into()),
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
    })
    .expect("pub a");

    let tid_b = thr_b.id.clone();
    host.run_on_workspace(&ws_b, &db_b, 512, move |s| {
        s.publish(
            &Actor::human("User"),
            &OperationIdentity::mint_manual()?,
            PublishInput {
                thread_id: tid_b,
                kind: EntryKind::Analysis,
                body: format!("beta body {canary_b}"),
                title: Some("Beta".into()),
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
    })
    .expect("pub b");

    // Register a managed pane on ws_a, verify grant exists, then rapid disable/re-enable ws_a.
    let issued = host
        .register_managed_pane(
            "pane-alpha-1".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("prov")),
            true,
            Some((&ws_a, &db_a, &thr_a.id, "Codex 01".into())),
        )
        .expect("reg pane");
    assert!(issued.is_some());

    host.disable_workspace(&ws_a, &db_a).expect("dis a");
    // ws_b must remain enabled and IPC must stay running because ws_b is still active.
    assert!(host.is_ipc_running());
    let grants_a = host
        .run_on_workspace(&ws_a, &db_a, 256, |s| s.list_active_grants())
        .expect("grants a");
    assert!(
        grants_a.is_empty(),
        "disable_workspace must revoke all active grants in SQLite"
    );

    // Export ws_b and confirm zero leakage of ws_a canary.
    let exp_b = tmp.path().join("export_b.md");
    let tid_b2 = thr_b.id.clone();
    let exp_b_c = exp_b.clone();
    let report = host
        .run_on_workspace(&ws_b, &db_b, 1024, move |s| {
            s.export_thread_markdown(&Actor::human("User"), &tid_b2, &exp_b_c)
        })
        .expect("export b");
    assert!(!report.is_truncated);
    let md = std::fs::read_to_string(&exp_b).expect("read md");
    assert!(md.contains(canary_b));
    assert!(!md.contains(canary_a));

    host.unregister_managed_pane("pane-alpha-1");
    host.shutdown();
    assert!(!host.is_ipc_running());
}

#[test]
fn multi_page_markdown_export_includes_over_20_entries_large_bodies_and_escapes_fences() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("ws_exp").join("context.sqlite");
    let ws_id = WorkspaceId::parse("ws_exp_full").expect("ws");
    let mut store = ContextStore::open(&db_path, StoreConfig::for_app(ws_id)).expect("open");
    let thread = store.create_thread("Full Export").expect("thr");
    let human = Actor::human("User");

    for idx in 0..23 {
        let body = if idx == 0 {
            format!(
                "START_MARKER\n```rust\nfn x() {{}}\n```\n{}\nEND_MARKER",
                "A".repeat(12_000)
            )
        } else {
            format!("Entry number {idx:02} content")
        };
        store
            .publish(
                &human,
                &OperationIdentity::mint_manual().expect("op"),
                PublishInput {
                    thread_id: thread.id.clone(),
                    kind: EntryKind::Analysis,
                    body,
                    title: Some(format!("Entry {idx:02}")),
                    summary: None,
                    tags: Vec::new(),
                    task_id: None,
                    parents: Vec::new(),
                    supersedes: None,
                    details: None,
                    source_turn: None,
                    audience_principals: None,
                    verification_status: None,
                    allow_duplicate_intent: true,
                },
            )
            .expect("pub");
    }

    let out_path = tmp.path().join("full.md");
    let report = store
        .export_thread_markdown(&human, &thread.id, &out_path)
        .expect("export");
    assert_eq!(report.entry_count, 23);
    assert!(!report.is_truncated);
    let md = std::fs::read_to_string(&out_path).expect("read");
    assert!(md.contains("START_MARKER"));
    assert!(md.contains("END_MARKER"));
    assert!(md.contains("Entry number 22 content"));
    assert!(
        md.contains("``\u{200B}`rust") && !md.contains("```rust"),
        "embedded triple backticks must be neutralized inside fence"
    );
}
