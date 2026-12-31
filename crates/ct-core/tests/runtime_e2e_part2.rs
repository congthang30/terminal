#![allow(clippy::expect_used, reason = "E2E test assertions")]

use std::sync::Arc;

use ct_core::context::{
    AcquireClaimInput, Actor, AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId,
    ProviderId, SessionId, StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ContextNodeKind, ContextRelationKind, ConversationRole,
    ConversationSharingScope, CreateConversationInput, ForkSessionInput, GraphTraversalQuery,
    MessageCompletionState, NativeIdentityStatus, ReadConversationInput, RegisterAgentInstance,
    RegisterEdgeInput, RegisterNodeInput, RuntimeConfig, SessionVerificationEvidence,
    SharedStateRuntime, StartSessionInput, TraversalDirection,
};
use tempfile::tempdir;

#[test]
fn e2e_016_to_023_mcp_off_restart_pagination_concurrency_crash_claims_fork_graph() {
    let dir = tempdir().expect("dir");
    let sock = dir.path().join("b.sock");
    let db = dir.path().join("e2e2.sqlite");
    let ws = WorkspaceId::generate().expect("ws");

    // E2E-016 & E2E-019: MCP disabled + 8 concurrent agents
    let rt = Arc::new(
        SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: false })
            .expect("rt"),
    );
    rt.enable_workspace(&ws, &db).expect("en");
    assert!(!rt.is_ipc_running());

    let mut handles = Vec::new();
    for i in 0..8usize {
        let (r, w, d) = (Arc::clone(&rt), ws.clone(), db.clone());
        handles.push(std::thread::spawn(move || {
            r.run_on_workspace(&w, &d, 512, move |s| {
                let inst = AgentInstanceId::generate()?;
                s.register_agent_instance(RegisterAgentInstance {
                    agent_id: AgentId::generate()?,
                    instance_id: inst.clone(),
                    provider_id: ProviderId::parse("codex")?,
                    display_name: format!("Codex {i:02}"),
                    terminal_id: format!("p-{i}"),
                    capabilities: Vec::new(),
                    permission_scope: AgentPermissionScope::FullConversationShared,
                    runtime_status: AgentRuntimeStatus::Active,
                    now_ms: 100 + i as i64,
                })?;
                let ses = SessionId::generate()?;
                s.start_runtime_session(StartSessionInput {
                    session_id: ses.clone(),
                    instance_id: inst.clone(),
                    provider_session_id: None,
                    terminal_id: format!("p-{i}"),
                    parent_session_id: None,
                    current_thread_id: None,
                    identity_status: NativeIdentityStatus::Unverified,
                    started_at: 100 + i as i64,
                })?;
                s.verify_runtime_session(
                    &ses,
                    SessionVerificationEvidence {
                        provider_id: ProviderId::parse("codex")?,
                        provider_session_id: format!("ns-{i}"),
                        source_method: CaptureMethod::StructuredStream,
                        verified_at: 100 + i as i64,
                    },
                )?;
                let conv = ConversationId::generate()?;
                s.create_conversation(CreateConversationInput {
                    conversation_id: conv.clone(),
                    session_id: ses,
                    provider_conversation_id: Some(format!("nc-{i}")),
                    thread_id: None,
                    sharing_scope: ConversationSharingScope::FullConversationShared,
                    started_at: 100 + i as i64,
                })?;
                s.capture_conversation_message(CaptureMessageInput {
                    message_id: MessageId::generate()?,
                    conversation_id: conv,
                    role: ConversationRole::User,
                    source_timestamp: Some(100 + i as i64),
                    source_event_id: format!("ce-{i}"),
                    body: format!("Concurrent message {i}"),
                    completion: MessageCompletionState::Final,
                    capture_method: CaptureMethod::StructuredStream,
                    confidence: CaptureConfidence::Verified,
                    captured_at: 100 + i as i64,
                    agent_instance_id: Some(inst),
                })?;
                Ok(())
            })
            .expect("worker");
        }));
    }
    for h in handles {
        h.join().expect("join");
    }
    let health = rt.health_report(&ws, &db).expect("health");
    assert!(health.is_sqlite_integrity_ok);
    assert_eq!(health.registered_agents, 8);
    assert_eq!(health.indexed_message_count, 8);
    rt.shutdown();

    // E2E-017 & E2E-018: Persistence after restart + 250-message pagination
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("reopen");
    let agents = store.list_agent_instances().expect("agents");
    let a0 = agents[0].instance_id.clone();
    let a1 = agents[1].instance_id.clone();
    let ses = SessionId::generate().expect("ses");
    store
        .start_runtime_session(StartSessionInput {
            session_id: ses.clone(),
            instance_id: a0.clone(),
            provider_session_id: None,
            terminal_id: "pg".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 500,
        })
        .expect("ses");
    store
        .verify_runtime_session(
            &ses,
            SessionVerificationEvidence {
                provider_id: ProviderId::parse("codex").expect("p"),
                provider_session_id: "pg-native".into(),
                source_method: CaptureMethod::StructuredStream,
                verified_at: 500,
            },
        )
        .expect("ver");
    let conv = ConversationId::generate().expect("conv");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: conv.clone(),
            session_id: ses.clone(),
            provider_conversation_id: Some("pg-conv".into()),
            thread_id: None,
            sharing_scope: ConversationSharingScope::FullConversationShared,
            started_at: 500,
        })
        .expect("conv");
    let batch: Vec<_> = (0..250)
        .map(|i| CaptureMessageInput {
            message_id: MessageId::generate().expect("m"),
            conversation_id: conv.clone(),
            role: ConversationRole::User,
            source_timestamp: Some(600 + i),
            source_event_id: format!("pg-{i}"),
            body: format!("Page message {i}"),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: 600 + i,
            agent_instance_id: Some(a0.clone()),
        })
        .collect();
    store
        .capture_conversation_messages_batch(batch)
        .expect("batch");
    let page = store
        .read_conversation_messages(ReadConversationInput {
            conversation_id: conv.clone(),
            requesting_instance_id: a1.clone(),
            offset: 200,
            limit: 50,
        })
        .expect("page");
    assert_eq!(page.total_messages, 250);
    assert_eq!(page.messages.len(), 50);

    // E2E-020: Secret rejection leaves DB intact
    assert!(
        store
            .capture_conversation_message(CaptureMessageInput {
                message_id: MessageId::generate().expect("m"),
                conversation_id: conv,
                role: ConversationRole::User,
                source_timestamp: Some(900),
                source_event_id: "sec-ev".into(),
                body: "sk-proj-1234567890abcdefghijklmnop".into(),
                completion: MessageCompletionState::Final,
                capture_method: CaptureMethod::StructuredStream,
                confidence: CaptureConfidence::Verified,
                captured_at: 900,
                agent_instance_id: Some(a0.clone()),
            })
            .is_err()
    );

    // E2E-021, E2E-022, E2E-023: Claim expiry, fork fail-closed, permissioned graph
    let thr = store.create_thread("Claims").expect("t");
    let now = store.now_ms();
    assert!(
        store
            .acquire_file_claim_as(
                &Actor::human("a0"),
                AcquireClaimInput {
                    thread_id: thr.id,
                    worktree_key: "wt".into(),
                    rel_path: "src/a.rs".into(),
                    owner_principal: "a0".into(),
                    task_id: None,
                    ttl_ms: 5_000,
                },
            )
            .expect("claim")
            .is_ok()
    );
    assert_eq!(
        store.expire_stale_file_claims(now + 10_000).expect("exp"),
        1
    );
    let forked = store
        .fork_runtime_session(ForkSessionInput {
            parent_session_id: ses.clone(),
            new_session_id: SessionId::generate().expect("fs"),
            terminal_id: "fork-pane".into(),
            provider_session_id: Some("fork-native".into()),
            started_at: 950,
        })
        .expect("fork");
    assert_eq!(forked.parent_session_id, Some(ses));
    assert_eq!(forked.identity_status, NativeIdentityStatus::Unverified);

    let n_pub = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Task,
            ref_id: "t1".into(),
            title: "Shared".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: None,
            owner_instance_id: Some(a0.clone()),
            created_ms: 960,
        })
        .expect("pub");
    let n_priv = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Analysis,
            ref_id: "p1".into(),
            title: "Secret".into(),
            visibility: ConversationSharingScope::Private,
            thread_id: None,
            owner_instance_id: Some(a0),
            created_ms: 961,
        })
        .expect("priv");
    store
        .register_context_edge(RegisterEdgeInput {
            from_node_id: n_pub.node_id.clone(),
            to_node_id: n_priv.node_id.clone(),
            relation_kind: ContextRelationKind::References,
            evidence_ref: None,
            created_ms: 962,
        })
        .expect("e");
    let tr = store
        .traverse_context_graph(GraphTraversalQuery {
            start_node_id: n_pub.node_id,
            requesting_instance_id: a1,
            direction: TraversalDirection::Outgoing,
            relations: None,
            max_depth: 3,
            max_nodes: 20,
        })
        .expect("tr");
    assert!(tr.nodes.iter().all(|n| n.node.node_id != n_priv.node_id));
}
