#![allow(clippy::expect_used, reason = "E2E test assertions")]

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ConversationRole, ConversationSharingScope, CreateConversationInput,
    EventVisibility, MessageCompletionState, NativeIdentityStatus, RegisterAgentInstance,
    ResolveContextRequest, RuntimeEventBus, RuntimeSyncNotice, SessionVerificationEvidence,
    StartSessionInput, TokenBudgetPreset, compile_context_package,
};
use tempfile::tempdir;

#[test]
fn e2e_024_to_030_delete_replay_negative_agent_budget_and_lag_recovery() {
    let dir = tempdir().expect("dir");
    let db = dir.path().join("e2e3.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("open");
    let agy = AgentInstanceId::generate().expect("agy");
    let codex = AgentInstanceId::generate().expect("codex");
    for (inst, prov, name) in [(&agy, "agy", "Agy 01"), (&codex, "codex", "Codex 01")] {
        store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("a"),
                instance_id: inst.clone(),
                provider_id: ProviderId::parse(prov).expect("p"),
                display_name: name.into(),
                terminal_id: "t".into(),
                capabilities: Vec::new(),
                permission_scope: AgentPermissionScope::FullConversationShared,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms: 10,
            })
            .expect("r");
    }
    let ses = SessionId::generate().expect("s");
    store
        .start_runtime_session(StartSessionInput {
            session_id: ses.clone(),
            instance_id: agy.clone(),
            provider_session_id: None,
            terminal_id: "t".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 11,
        })
        .expect("s");
    store
        .verify_runtime_session(
            &ses,
            SessionVerificationEvidence {
                provider_id: ProviderId::parse("agy").expect("p"),
                provider_session_id: "agy-n".into(),
                source_method: CaptureMethod::StructuredStream,
                verified_at: 12,
            },
        )
        .expect("v");
    let conv = ConversationId::generate().expect("c");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: conv.clone(),
            session_id: ses,
            provider_conversation_id: Some("ac".into()),
            thread_id: None,
            sharing_scope: ConversationSharingScope::FullConversationShared,
            started_at: 13,
        })
        .expect("c");
    store
        .capture_conversation_message(CaptureMessageInput {
            message_id: MessageId::generate().expect("m"),
            conversation_id: conv.clone(),
            role: ConversationRole::User,
            source_timestamp: Some(14),
            source_event_id: "long-1".into(),
            body: "x".repeat(4000),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: 14,
            agent_instance_id: Some(agy.clone()),
        })
        .expect("cap");

    // E2E-026: Wrong-agent negative retrieval
    let neg = store
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex.clone(),
            prompt: "Claude vừa nói gì?".into(),
            thread_id: None,
            now_ms: 20,
        })
        .expect("neg");
    assert!(neg.exact_messages.is_empty());
    assert!(!neg.missing_info.is_empty());

    // E2E-027..029: Source refs, zero embedding model, budget cap preserves mandatory constraints
    let bundle = store
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex.clone(),
            prompt: "Agy vừa nói gì?".into(),
            thread_id: None,
            now_ms: 21,
        })
        .expect("b");
    let pkg = compile_context_package(
        &bundle,
        TokenBudgetPreset::Custom(300),
        &["MUST preserve auth check".into()],
    );
    assert!(pkg.truncated);
    assert!(pkg.rendered_text.contains("MUST preserve auth check"));
    assert!(!pkg.source_references.is_empty());

    // E2E-024: Deleted conversation never reappears after FTS rebuild
    assert!(
        store
            .delete_conversation(&conv, Some(&agy), 30)
            .expect("del")
    );
    assert_eq!(
        store.rebuild_conversation_search_index().expect("rebuild"),
        0
    );
    let after_del = store
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex.clone(),
            prompt: "Agy vừa nói gì?".into(),
            thread_id: None,
            now_ms: 35,
        })
        .expect("after");
    assert!(after_del.exact_messages.is_empty());

    // E2E-030: Lagged bus subscriber recovers missed events via SQLite delta
    let bus = RuntimeEventBus::new(16);
    let rx = bus.subscribe("lagged-client");
    for seq in 1..=25 {
        let _ = bus.publish(RuntimeSyncNotice {
            workspace_id: ws.clone(),
            event_sequence: seq,
            workspace_revision: 1,
            event_type: "Ev".into(),
            visibility: EventVisibility::WorkspaceShared,
        });
    }
    assert_eq!(rx.try_iter().count(), 16);
    let delta = store.get_workspace_delta(&codex, 0, 50).expect("delta");
    assert!(delta.events.len() >= 3);
}
