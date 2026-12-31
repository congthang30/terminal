#![cfg(feature = "mcp")]
#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_context_mcp::tools::AdapterSession;
use ct_core::context::{
    AgentId, AgentInstanceId, BootstrapGrantPayload, ConnectionId, ConnectionVerificationLevel,
    ContextStore, ConversationId, CreateGrantInput, GrantScope, MessageId, PaneGeneration,
    ProviderId, SessionId, StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ConversationRole, ConversationSharingScope, CreateConversationInput,
    MessageCompletionState, NativeIdentityStatus, RegisterAgentInstance,
    SessionVerificationEvidence, StartSessionInput,
};
use serde_json::{Value, json};
use tempfile::tempdir;

#[test]
fn m10_02_canonical_thread_delta_isolates_threads_and_paginates_accurately() {
    let dir = tempdir().expect("tmp");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("store");
    store.set_workspace_enabled(true).expect("enable");
    let t1 = store.create_thread("Thread One").expect("t1");
    let t2 = store.create_thread("Thread Two").expect("t2");

    let ag_a = AgentInstanceId::generate().expect("a");
    let ag_b = AgentInstanceId::generate().expect("b");
    let ag_c = AgentInstanceId::generate().expect("c");
    for (inst, name, scope) in [
        (
            &ag_a,
            "Agy T1",
            AgentPermissionScope::FullConversationShared,
        ),
        (&ag_b, "Codex T1", AgentPermissionScope::ThreadShared),
        (
            &ag_c,
            "Claude T2",
            AgentPermissionScope::FullConversationShared,
        ),
    ] {
        store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("aid"),
                instance_id: inst.clone(),
                provider_id: ProviderId::parse("codex").expect("prov"),
                display_name: name.into(),
                terminal_id: "t".into(),
                capabilities: Vec::new(),
                permission_scope: scope,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms: 100,
            })
            .expect("reg");
    }

    for (inst, tid, tag, count) in [(&ag_a, &t1.id, "t1", 3usize), (&ag_c, &t2.id, "t2", 3usize)] {
        store
            .update_agent_thread(inst, Some(tid), 150)
            .expect("bind thread");
        let sid = SessionId::parse(format!("ses_{tag}_01")).expect("sid");
        let cid = ConversationId::parse(format!("cv_{tag}_01")).expect("cid");
        store
            .start_runtime_session(StartSessionInput {
                session_id: sid.clone(),
                instance_id: inst.clone(),
                provider_session_id: None,
                terminal_id: "t".into(),
                parent_session_id: None,
                current_thread_id: Some(tid.clone()),
                identity_status: NativeIdentityStatus::Unverified,
                started_at: 200,
            })
            .expect("ses");
        store
            .verify_runtime_session(
                &sid,
                SessionVerificationEvidence {
                    provider_id: ProviderId::parse("codex").expect("prov"),
                    provider_session_id: format!("native-{tag}"),
                    source_method: CaptureMethod::SessionFile,
                    verified_at: 200,
                },
            )
            .expect("verify");
        store
            .create_conversation(CreateConversationInput {
                conversation_id: cid.clone(),
                session_id: sid,
                provider_conversation_id: None,
                thread_id: Some(tid.clone()),
                sharing_scope: ConversationSharingScope::ThreadShared,
                started_at: 200,
            })
            .expect("conv");
        for idx in 0..count {
            store
                .capture_conversation_message(CaptureMessageInput {
                    message_id: MessageId::generate().expect("mid"),
                    conversation_id: cid.clone(),
                    role: ConversationRole::Assistant,
                    source_timestamp: Some(300 + idx as i64),
                    source_event_id: format!("ev-{tag}-{idx}"),
                    body: format!("message {tag} #{idx}"),
                    completion: MessageCompletionState::Final,
                    capture_method: CaptureMethod::SessionFile,
                    confidence: CaptureConfidence::Verified,
                    captured_at: 300 + idx as i64,
                    agent_instance_id: Some(inst.clone()),
                })
                .expect("msg");
        }
    }

    let conn = ConnectionId::generate().expect("conn");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: t1.id.clone(),
            principal: "codex:b".into(),
            instance_id: ag_b.clone(),
            connection_id: conn.clone(),
            conversation_key: None,
            scope: GrantScope {
                can_read_list: true,
                can_read_metadata: true,
                can_read_body: true,
                allowed_write_kinds: Vec::new(),
                can_supersede_any: false,
                single_doc_ref: None,
                single_doc_consumed: false,
                verification_level: ConnectionVerificationLevel::PaneVerified,
            },
            ttl_ms: 3_600_000,
        })
        .expect("grant");
    let mut b_sess = AdapterSession::from_bound(BootstrapGrantPayload {
        workspace_id: ws,
        db_path: db,
        thread_id: t1.id,
        grant_id: grant.id,
        principal: grant.principal,
        author_label: "Codex T1".into(),
        provider: ProviderId::parse("codex").ok(),
        connection_id: conn,
        conversation_key: None,
        pane_generation: PaneGeneration(1),
    })
    .expect("session");

    // Page 1 (limit=2): Agent B MUST see Agent A's T1 events (via canonical conversation->thread join),
    // and ZERO T2 events!
    let p1 = b_sess.call_tool(
        "context_get_delta",
        json!({ "after_sequence": 0, "limit": 2 }),
    );
    assert_eq!(p1["isError"], false, "p1 failed: {p1}");
    let d1: Value =
        serde_json::from_str(p1["content"][0]["text"].as_str().expect("txt")).expect("j");
    assert_eq!(d1["events"].as_array().expect("a").len(), 2);
    assert_eq!(d1["has_more"], true);
    for ev in d1["events"].as_array().expect("a") {
        assert!(
            !ev["payload_json"]
                .as_str()
                .unwrap_or("")
                .contains("cv_t2_01")
        );
    }

    // Page 2 from to_sequence: gets remaining 2 T1 events (1 ConversationCreated + 3 MessageCaptured = 4 total)
    let p2 = b_sess.call_tool(
        "context_get_delta",
        json!({ "after_sequence": d1["to_sequence"].as_i64().expect("seq"), "limit": 10 }),
    );
    assert_eq!(p2["isError"], false, "p2 failed: {p2}");
    let d2: Value =
        serde_json::from_str(p2["content"][0]["text"].as_str().expect("txt")).expect("j");
    assert_eq!(d2["events"].as_array().expect("a").len(), 2);
    assert_eq!(d2["has_more"], false);
    for ev in d2["events"].as_array().expect("a") {
        assert!(
            !ev["payload_json"]
                .as_str()
                .unwrap_or("")
                .contains("cv_t2_01")
        );
    }
}
