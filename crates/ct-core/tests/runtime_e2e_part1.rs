#![allow(clippy::expect_used, reason = "E2E test assertions")]

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ContextNodeKind, ContextRelationKind, ConversationRole,
    ConversationSharingScope, CreateConversationInput, MessageCompletionState,
    NativeIdentityStatus, RegisterAgentInstance, RegisterEdgeInput, RegisterNodeInput,
    ResolveContextRequest, SessionVerificationEvidence, StartSessionInput,
};
use tempfile::tempdir;

fn reg_verified(
    store: &mut ContextStore,
    provider: &str,
    name: &str,
    ts: i64,
) -> (AgentInstanceId, ConversationId) {
    let inst = AgentInstanceId::generate().expect("inst");
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("aid"),
            instance_id: inst.clone(),
            provider_id: ProviderId::parse(provider).expect("prov"),
            display_name: name.into(),
            terminal_id: format!("term-{name}"),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::FullConversationShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: ts,
        })
        .expect("reg");
    let ses = SessionId::generate().expect("ses");
    store
        .start_runtime_session(StartSessionInput {
            session_id: ses.clone(),
            instance_id: inst.clone(),
            provider_session_id: None,
            terminal_id: format!("term-{name}"),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: ts,
        })
        .expect("ses");
    store
        .verify_runtime_session(
            &ses,
            SessionVerificationEvidence {
                provider_id: ProviderId::parse(provider).expect("prov"),
                provider_session_id: format!("native-{provider}-{ts}"),
                source_method: CaptureMethod::StructuredStream,
                verified_at: ts,
            },
        )
        .expect("ver");
    let conv = ConversationId::generate().expect("conv");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: conv.clone(),
            session_id: ses,
            provider_conversation_id: Some(format!("pconv-{provider}-{ts}")),
            thread_id: None,
            sharing_scope: ConversationSharingScope::FullConversationShared,
            started_at: ts,
        })
        .expect("conv");
    (inst, conv)
}

fn cap_final(
    store: &mut ContextStore,
    inst: &AgentInstanceId,
    conv: &ConversationId,
    role: ConversationRole,
    ev_id: &str,
    body: &str,
    ts: i64,
) {
    store
        .capture_conversation_message(CaptureMessageInput {
            message_id: MessageId::generate().expect("mid"),
            conversation_id: conv.clone(),
            role,
            source_timestamp: Some(ts),
            source_event_id: ev_id.into(),
            body: body.into(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: ts,
            agent_instance_id: Some(inst.clone()),
        })
        .expect("cap");
}

#[test]
fn e2e_001_to_005_cross_agent_workflow_instances_restart_and_revoke() {
    let dir = tempdir().expect("dir");
    let db = dir.path().join("e2e1.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("open");

    let (agy1, c_agy1) = reg_verified(&mut store, "agy", "Agy 01", 10);
    let (agy2, c_agy2) = reg_verified(&mut store, "agy", "Agy 02", 11);
    let (codex, c_codex) = reg_verified(&mut store, "codex", "Codex 01", 12);
    let (claude, _) = reg_verified(&mut store, "claude", "Claude 01", 13);
    let (gemini, _) = reg_verified(&mut store, "gemini", "Gemini 01", 14);

    // E2E-001 & E2E-003: Agy 01 vs Agy 02 exact messages
    cap_final(
        &mut store,
        &agy1,
        &c_agy1,
        ConversationRole::User,
        "e1",
        "Hello Agy 01 exact",
        20,
    );
    cap_final(
        &mut store,
        &agy2,
        &c_agy2,
        ConversationRole::User,
        "e2",
        "Hello Agy 02 exact",
        21,
    );
    let b1 = store
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex.clone(),
            prompt: "Trích nguyên văn câu tao vừa gửi cho Agy 01".into(),
            thread_id: None,
            now_ms: 50,
        })
        .expect("b1");
    assert_eq!(b1.exact_messages[0].body, "Hello Agy 01 exact");
    let b2 = store
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex.clone(),
            prompt: "Trích nguyên văn câu tao vừa gửi cho Agy 02".into(),
            thread_id: None,
            now_ms: 50,
        })
        .expect("b2");
    assert_eq!(b2.exact_messages[0].body, "Hello Agy 02 exact");

    // E2E-002: Codex -> Agy -> Claude -> Gemini workflow
    cap_final(
        &mut store,
        &codex,
        &c_codex,
        ConversationRole::Assistant,
        "e3",
        "Phân tích lỗi tracking bàn tay: frame drop ở camera",
        25,
    );
    let n_ana = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Analysis,
            ref_id: "ana-hand".into(),
            title: "Hand tracking analysis".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: None,
            owner_instance_id: Some(codex),
            created_ms: 26,
        })
        .expect("ana");
    let n_imp = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Implementation,
            ref_id: "imp-hand".into(),
            title: "Fix frame drop".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: None,
            owner_instance_id: Some(agy1),
            created_ms: 27,
        })
        .expect("imp");
    store
        .register_context_edge(RegisterEdgeInput {
            from_node_id: n_imp.node_id,
            to_node_id: n_ana.node_id,
            relation_kind: ContextRelationKind::Implements,
            evidence_ref: None,
            created_ms: 28,
        })
        .expect("edge");
    let b_gem = store
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: gemini,
            prompt: "Code theo phân tích của Codex về tracking bàn tay".into(),
            thread_id: None,
            now_ms: 60,
        })
        .expect("gem");
    assert!(!b_gem.exact_messages.is_empty());

    // E2E-004: Checkpoint + restart recovery
    let seq = store.latest_runtime_event_sequence().expect("seq");
    store
        .save_runtime_checkpoint("claude-sync", seq, 70)
        .expect("cp");
    drop(store);
    let mut reopened = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("reopen");
    assert_eq!(
        reopened
            .get_runtime_checkpoint("claude-sync")
            .expect("cp")
            .expect("some")
            .last_sequence,
        seq
    );

    // E2E-005: Permission revocation immediately blocks Claude
    reopened
        .update_agent_permission_scope(&claude, AgentPermissionScope::Private, 80)
        .expect("revoke");
    let b_rev = reopened
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: claude,
            prompt: "Trích nguyên văn câu tao vừa gửi cho Agy 01".into(),
            thread_id: None,
            now_ms: 85,
        })
        .expect("rev");
    assert!(b_rev.exact_messages.is_empty());
}
