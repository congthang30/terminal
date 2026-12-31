#![cfg(feature = "mcp")]
#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::sync::Arc;
use std::sync::atomic::AtomicI64;

use ct_context_mcp::tools::AdapterSession;
use ct_core::context::{
    AgentId, AgentInstanceId, BootstrapGrantPayload, ConnectionId, ConnectionVerificationLevel,
    ContextClock, ContextStore, CreateGrantInput, EntryId, EntryKind, EntryRef, GrantScope,
    PaneGeneration, ProviderId, StoreConfig, ThreadId, WorkspaceId, restore_verified_backup,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, DeliveryState, RegisterAgentInstance,
};
use serde_json::{Value, json};
use tempfile::tempdir;

fn assert_denied(res: &Value, _reason: &str, label: &str) {
    assert_eq!(res["isError"], true, "{label} must fail: {res}");
    let txt = res["content"][0]["text"].as_str().unwrap_or("");
    let err_json: Value = serde_json::from_str(txt).expect("structured error json");
    assert_eq!(
        err_json["code"].as_str(),
        Some("DENIED"),
        "{label} expected authorization error code DENIED, got: {txt}"
    );
}

fn reg_agent(store: &mut ContextStore, inst: &AgentInstanceId, name: &str) {
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("aid"),
            instance_id: inst.clone(),
            provider_id: ProviderId::parse("codex").expect("prov"),
            display_name: name.into(),
            terminal_id: "t".into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::ThreadShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: 100,
        })
        .expect("reg");
}

fn grant_scope(list: bool, body: bool, write: bool, single_doc: Option<EntryRef>) -> GrantScope {
    GrantScope {
        can_read_list: list,
        can_read_metadata: true,
        can_read_body: body,
        allowed_write_kinds: if write {
            vec![EntryKind::Decision]
        } else {
            Vec::new()
        },
        can_supersede_any: false,
        single_doc_ref: single_doc,
        single_doc_consumed: false,
        verification_level: ConnectionVerificationLevel::PaneVerified,
    }
}

fn make_session(
    store: &mut ContextStore,
    ws: &WorkspaceId,
    db: &std::path::Path,
    tid: &ThreadId,
    inst: &AgentInstanceId,
    scope: GrantScope,
) -> (AdapterSession, ct_core::context::GrantId) {
    let conn = ConnectionId::generate().expect("conn");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: tid.clone(),
            principal: format!("codex:{}", inst.as_str()),
            instance_id: inst.clone(),
            connection_id: conn.clone(),
            conversation_key: None,
            scope,
            ttl_ms: 3_600_000,
        })
        .expect("grant");
    let sess = AdapterSession::from_bound(BootstrapGrantPayload {
        workspace_id: ws.clone(),
        db_path: db.to_path_buf(),
        thread_id: tid.clone(),
        grant_id: grant.id.clone(),
        principal: grant.principal,
        author_label: "Codex".into(),
        provider: ProviderId::parse("codex").ok(),
        connection_id: conn,
        conversation_key: None,
        pane_generation: PaneGeneration(1),
    })
    .expect("session");
    (sess, grant.id)
}

#[test]
fn m10_04_and_m10_05_full_9_tool_auth_matrix_and_delivery_ack_e2e() {
    let dir = tempdir().expect("tmp");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("store");
    store.set_workspace_enabled(true).expect("enable");
    let thr = store.create_thread("Matrix").expect("thr");

    let ag_sd = AgentInstanceId::generate().expect("sd");
    let ag_meta = AgentInstanceId::generate().expect("meta");
    let ag_rw = AgentInstanceId::generate().expect("rw");
    let ag_exp = AgentInstanceId::generate().expect("exp");
    for (inst, name) in [
        (&ag_sd, "SingleDoc"),
        (&ag_meta, "MetaOnly"),
        (&ag_rw, "ReadWrite"),
        (&ag_exp, "Expired"),
    ] {
        reg_agent(&mut store, inst, name);
    }

    // 1. SingleDocument MUST be denied on ALL 9 tools with valid args & exact error
    let (mut sd_sess, _) = make_session(
        &mut store,
        &ws,
        &db,
        &thr.id,
        &ag_sd,
        grant_scope(
            false,
            true,
            true,
            Some(EntryRef {
                id: EntryId::generate().expect("eid"),
                version: 1,
            }),
        ),
    );
    for (tool, args) in [
        ("workspace_get_state", json!({})),
        ("agent_list", json!({})),
        ("conversation_get_latest", json!({})),
        ("conversation_get_messages", json!({ "limit": 5 })),
        ("conversation_search", json!({ "query": "hello" })),
        ("context_get", json!({ "prompt": "summary" })),
        ("context_get_delta", json!({ "after_sequence": 0 })),
        (
            "context_acknowledge",
            json!({ "delivery_id": "dlv_x", "context_revision": 0 }),
        ),
        ("evidence_get", json!({})),
    ] {
        assert_denied(&sd_sess.call_tool(tool, args), "single-document", tool);
    }

    // 2. Metadata-only: metadata tools PASS, body & write tools DENIED
    let (mut meta_sess, _) = make_session(
        &mut store,
        &ws,
        &db,
        &thr.id,
        &ag_meta,
        grant_scope(false, false, false, None),
    );
    for tool in [
        "workspace_get_state",
        "agent_list",
        "conversation_get_latest",
        "evidence_get",
    ] {
        assert_eq!(
            meta_sess.call_tool(tool, json!({}))["isError"],
            false,
            "{tool}"
        );
    }
    for (tool, args) in [
        ("conversation_get_messages", json!({ "limit": 5 })),
        ("conversation_search", json!({ "query": "hello" })),
        ("context_get", json!({ "prompt": "summary" })),
        ("context_get_delta", json!({ "after_sequence": 0 })),
    ] {
        assert_denied(&meta_sess.call_tool(tool, args), "body read", tool);
    }
    assert_denied(
        &meta_sess.call_tool(
            "context_acknowledge",
            json!({ "delivery_id": "dlv_x", "context_revision": 0 }),
        ),
        "read-only",
        "meta ack",
    );

    // 3. M10-05 E2E: Scoped ReadWrite context_get -> delivery_id -> context_acknowledge
    let (mut rw_sess, rw_gid) = make_session(
        &mut store,
        &ws,
        &db,
        &thr.id,
        &ag_rw,
        grant_scope(true, true, true, None),
    );
    let cg = rw_sess.call_tool("context_get", json!({ "prompt": "summarize thread" }));
    assert_eq!(cg["isError"], false, "context_get failed: {cg}");
    let cg_json: Value =
        serde_json::from_str(cg["content"][0]["text"].as_str().expect("t")).expect("j");
    let dlv_id = cg_json["delivery_id"]
        .as_str()
        .expect("delivery_id")
        .to_string();
    let rev = cg_json["workspace_revision"].as_i64().expect("rev");

    // Wrong revision MUST be denied
    let bad_rev = rw_sess.call_tool(
        "context_acknowledge",
        json!({ "delivery_id": dlv_id, "context_revision": rev + 99 }),
    );
    assert_denied(&bad_rev, "revision", "wrong rev ack");

    // Matching delivery_id & revision MUST succeed and update SQLite delivery state
    let ack = rw_sess.call_tool(
        "context_acknowledge",
        json!({ "delivery_id": dlv_id, "context_revision": rev, "understood_objective": "ok" }),
    );
    assert_eq!(ack["isError"], false, "ack failed: {ack}");
    let rec = store
        .get_context_delivery(&dlv_id)
        .expect("get")
        .expect("some");
    assert_eq!(rec.delivery_state, DeliveryState::Acknowledged);

    // 4. Expired grant (issued on Fake(100) clock, checked against System clock)
    let mut past_cfg = StoreConfig::for_app(ws.clone());
    past_cfg.clock = ContextClock::Fake(Arc::new(AtomicI64::new(100)));
    let mut past_store = ContextStore::open(&db, past_cfg).expect("past store");
    let (mut exp_sess, _) = make_session(
        &mut past_store,
        &ws,
        &db,
        &thr.id,
        &ag_exp,
        grant_scope(true, true, false, None),
    );
    drop(past_store);
    assert_denied(
        &exp_sess.call_tool("workspace_get_state", json!({})),
        "expired",
        "expired grant",
    );

    // 5. Revoked grant & Policy epoch mismatch (via verified backup restore) fail closed
    assert!(store.revoke_grant(&rw_gid).expect("revoke"));
    assert_denied(
        &rw_sess.call_tool("workspace_get_state", json!({})),
        "revoked",
        "revoked grant",
    );
    let (_, ep_gid) = make_session(
        &mut store,
        &ws,
        &db,
        &thr.id,
        &ag_rw,
        grant_scope(true, true, false, None),
    );
    let ep_grant = store
        .list_active_grants()
        .expect("grants")
        .into_iter()
        .find(|g| g.id == ep_gid)
        .expect("ep grant");
    let bak = dir.path().join("bak.sqlite");
    store.backup_to(&bak).expect("backup");
    drop(store);
    restore_verified_backup(&bak, &db, &ws, ContextClock::System.now_ms()).expect("restore");
    let mut ep_sess = AdapterSession::from_bound(BootstrapGrantPayload {
        workspace_id: ws,
        db_path: db,
        thread_id: thr.id,
        grant_id: ep_grant.id,
        principal: ep_grant.principal,
        author_label: "Codex".into(),
        provider: ProviderId::parse("codex").ok(),
        connection_id: ep_grant.connection_id,
        conversation_key: None,
        pane_generation: PaneGeneration(1),
    })
    .expect("ep session");
    assert_denied(
        &ep_sess.call_tool("workspace_get_state", json!({})),
        "policy epoch",
        "policy epoch mismatch",
    );
}
