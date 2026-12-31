#![allow(clippy::expect_used, reason = "production-path E2E assertions")]

mod common;

use ct_core::context::{
    Actor, AuthorizationMode, EntryId, EntryKind, EntryRef, OperationIdentity, ProviderId,
    SharedStateRuntime, WorkspaceId,
};
use serde_json::json;

use common::{McpChild, PairTarget, err_code, pair_and_approve, simple_publish};

#[test]
fn scenarios_a_and_e_four_step_mn_mocap_collaboration_restricted_fallback_and_restart() {
    let tmp = tempfile::tempdir().expect("tmp");
    let xdg_data = tmp.path().join("xdg-data");
    std::fs::create_dir_all(&xdg_data).expect("xdg");
    let sock = xdg_data
        .join("ct-terminal")
        .join("context")
        .join("bootstrap.sock");
    let db = tmp.path().join("mn_mocap").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_mn_mocap").expect("ws");

    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");
    let tid = host
        .run_on_workspace(&ws, &db, 512, |s| {
            let thr = s.create_thread("Hand Tracking")?;
            let op = OperationIdentity::mint_manual()?;
            s.publish(
                &Actor::human("User"),
                &op,
                simple_publish(
                    thr.id.clone(),
                    EntryKind::Requirement,
                    "Bàn tay 3D bị giật",
                    "Phân tích nguyên nhân bàn tay model 3D bị giật rồi sửa.",
                    None,
                ),
            )?;
            Ok(thr.id)
        })
        .expect("seed thread");
    let target = PairTarget {
        host: &host,
        ws: &ws,
        db: &db,
        tid: &tid,
    };

    // Step 1: Codex 01 via Managed Launch path (isolated pane + explicit Read+Write).
    host.register_managed_pane_authorized(
        "ws_mn:pane-codex".into(),
        std::process::id(),
        Some(ProviderId::parse("codex").expect("p")),
        true,
        Some((&ws, &db, &tid, "Codex 01".into())),
        AuthorizationMode::ExplicitUserThreadWrite,
        None,
    )
    .expect("register codex");
    let mut codex = McpChild::spawn(&xdg_data, true, "codex");
    codex.init();
    let pub_a = codex.call(
        "context_publish",
        json!({
            "kind": "analysis",
            "title": "Root cause wrist jitter",
            "body": "OneEuro filter min_cutoff quá cao và thiếu quaternion slerp."
        }),
    );
    assert_eq!(pub_a["isError"], false, "codex publish: {pub_a}");
    let analysis_id = pub_a["structuredContent"]["ref"]["id"]
        .as_str()
        .expect("aid")
        .to_string();
    let analysis_ref = EntryRef {
        id: EntryId::parse(&analysis_id).expect("eid"),
        version: 1,
    };

    // Step 2: Agy 01 via zero-socket-flag Manual Pairing (XDG_RUNTIME_DIR discovery).
    host.open_pairing_window().expect("open pair");
    let mut agy = McpChild::spawn(&xdg_data, true, "agy");
    agy.init();
    pair_and_approve(
        &target,
        &mut agy,
        AuthorizationMode::ExplicitUserThreadWrite,
        "agy",
        "Agy 01",
    );
    let srch_codex = agy.call(
        "context_search",
        json!({"kind": "analysis", "provider": "codex"}),
    );
    assert_eq!(srch_codex["structuredContent"]["resolution"], "unique");
    assert_eq!(
        srch_codex["structuredContent"]["items"][0]["ref"]["id"],
        analysis_id
    );
    let read_a = agy.call(
        "context_read",
        json!({"ref": {"id": analysis_id, "version": 1}}),
    );
    assert!(
        read_a["structuredContent"]["body"]
            .as_str()
            .expect("b")
            .contains("OneEuro")
    );
    let pub_impl = agy.call(
        "context_publish",
        json!({
            "kind": "implementation",
            "title": "Apply OneEuro + slerp",
            "body": "Đã hạ min_cutoff=0.4 và bật quaternion slerp cho wrist.",
            "parents": [{"id": analysis_id, "version": 1}],
            "details": {
                "changes": [{"file": "src/hand/filter.rs", "action": "modified"}],
                "tests": {"passed": 14, "failed": 0, "command": "cargo test hand"}
            }
        }),
    );
    assert_eq!(pub_impl["isError"], false, "agy impl: {pub_impl}");
    let impl_id = pub_impl["structuredContent"]["ref"]["id"]
        .as_str()
        .expect("iid")
        .to_string();

    // Step 3: Claude 01 via Manual Pairing reviews Agy against Codex analysis.
    let mut claude = McpChild::spawn(&xdg_data, true, "claude");
    claude.init();
    pair_and_approve(
        &target,
        &mut claude,
        AuthorizationMode::ExplicitUserThreadWrite,
        "claude",
        "Claude 01",
    );
    let srch_agy = claude.call(
        "context_search",
        json!({"kind": "implementation", "provider": "agy"}),
    );
    assert_eq!(srch_agy["structuredContent"]["resolution"], "unique");
    let pub_rev = claude.call(
        "context_publish",
        json!({
            "kind": "review",
            "title": "Review wrist filter",
            "body": "Thiếu clamp dt khi frame drop > 100ms.",
            "parents": [{"id": analysis_id, "version": 1}, {"id": impl_id, "version": 1}]
        }),
    );
    assert_eq!(pub_rev["isError"], false);
    let review_id = pub_rev["structuredContent"]["ref"]["id"]
        .as_str()
        .expect("rid")
        .to_string();

    // Step 4: Agy 01 searches provider=claude review and publishes Fix.
    let srch_rev = agy.call(
        "context_search",
        json!({"kind": "review", "provider": "claude"}),
    );
    assert_eq!(srch_rev["structuredContent"]["resolution"], "unique");
    let pub_fix = agy.call(
        "context_publish",
        json!({
            "kind": "fix",
            "title": "Clamp dt on frame drop",
            "body": "Đã clamp dt <= 0.05s và thêm test frame drop.",
            "parents": [{"id": review_id, "version": 1}, {"id": impl_id, "version": 1}]
        }),
    );
    assert_eq!(pub_fix["isError"], false);

    // Restricted Single-Document fallback: Gemini 01 only receives analysis_ref (1-shot).
    let mut gemini = McpChild::spawn(&xdg_data, true, "gemini");
    gemini.init();
    pair_and_approve(
        &target,
        &mut gemini,
        AuthorizationMode::SingleDocument(analysis_ref),
        "gemini",
        "Gemini 01",
    );
    assert_eq!(
        err_code(&gemini.call("context_task_list", json!({}))),
        "DENIED"
    );
    assert_eq!(
        err_code(&gemini.call(
            "context_read",
            json!({"ref": {"id": impl_id, "version": 1}})
        )),
        "DENIED"
    );
    let g_ok = gemini.call(
        "context_read",
        json!({"ref": {"id": analysis_id, "version": 1}}),
    );
    assert_eq!(g_ok["isError"], false);
    assert_eq!(
        err_code(&gemini.call(
            "context_read",
            json!({"ref": {"id": analysis_id, "version": 1}})
        )),
        "DENIED"
    );

    // Scenario E: Restart host on same DB -> 5 entries persist; revoked/consumed stay DENIED.
    host.unregister_all_managed_panes();
    host.shutdown();
    drop(host);

    let host2 = SharedStateRuntime::new(sock).expect("host2");
    host2.enable_workspace(&ws, &db).expect("re-enable");
    let count = host2
        .run_on_workspace(&ws, &db, 512, move |s| {
            let out = s.search(
                &Actor::human("User"),
                &tid,
                ct_core::context::SearchInput {
                    limit: Some(20),
                    ..Default::default()
                },
            )?;
            Ok(out.items.len())
        })
        .expect("reopen search");
    assert_eq!(count, 5, "Requirement + Analysis + Impl + Review + Fix");
    assert_eq!(err_code(&codex.call("context_search", json!({}))), "DENIED");

    let _ = codex.close_and_read_stderr();
    let _ = agy.close_and_read_stderr();
    let _ = claude.close_and_read_stderr();
    let _ = gemini.close_and_read_stderr();
    host2.shutdown();
}
