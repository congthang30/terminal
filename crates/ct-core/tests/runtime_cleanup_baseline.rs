#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::config_types::{AppConfig, SavedContextState};
use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ConversationRole, ConversationSharingScope, CreateConversationInput,
    MessageCompletionState, NativeIdentityStatus, RegisterAgentInstance, ResolveContextRequest,
    SessionVerificationEvidence, StartSessionInput,
};
use tempfile::tempdir;

#[test]
fn m0_legacy_config_with_force_dom_renderer_deserializes() {
    let raw = r#"
profileName = "Dev"
forceDomRenderer = true
"#;
    let cfg: AppConfig = toml::from_str(raw).expect("legacy config must deserialize");
    assert_eq!(cfg.profile_name, "Dev");
    assert!(cfg.force_dom_renderer);

    let saved: SavedContextState =
        toml::from_str("isEnabled = true\n").expect("legacy saved state");
    assert!(saved.is_enabled);
}

#[test]
fn m0_multi_instance_isolation_secret_filter_and_readonly_delivery() {
    let dir = tempdir().expect("tmp");
    let db_a = dir.path().join("ws_a.sqlite");
    let db_b = dir.path().join("ws_b.sqlite");
    let ws_a = WorkspaceId::parse("ws_alpha").expect("ws a");
    let ws_b = WorkspaceId::parse("ws_beta").expect("ws b");

    let mut store_a = ContextStore::open(&db_a, StoreConfig::for_app(ws_a.clone())).expect("a");
    let mut store_b = ContextStore::open(&db_b, StoreConfig::for_app(ws_b.clone())).expect("b");

    let agy_1 = AgentInstanceId::generate().expect("id");
    let agy_2 = AgentInstanceId::generate().expect("id");
    let codex_1 = AgentInstanceId::generate().expect("id");
    for (id, prov, name, term) in [
        (&agy_1, "agy", "Agy 01", "p1"),
        (&agy_2, "agy", "Agy 02", "p2"),
        (&codex_1, "codex", "Codex 01", "p3"),
    ] {
        store_a
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("aid"),
                instance_id: id.clone(),
                provider_id: ProviderId::parse(prov).expect("prov"),
                display_name: name.into(),
                terminal_id: term.into(),
                capabilities: Vec::new(),
                permission_scope: AgentPermissionScope::FullConversationShared,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms: 100,
            })
            .expect("reg");
    }

    let mut convs = Vec::new();
    for (iid, native, ts) in [(&agy_1, "nat-1", 110), (&agy_2, "nat-2", 115)] {
        let sid = SessionId::generate().expect("sid");
        store_a
            .start_runtime_session(StartSessionInput {
                session_id: sid.clone(),
                instance_id: iid.clone(),
                provider_session_id: None,
                terminal_id: "t".into(),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: ts,
            })
            .expect("session");
        store_a
            .verify_runtime_session(
                &sid,
                SessionVerificationEvidence {
                    provider_id: ProviderId::parse("agy").expect("agy"),
                    provider_session_id: native.into(),
                    source_method: CaptureMethod::StructuredStream,
                    verified_at: ts,
                },
            )
            .expect("verify");
        let cid = ConversationId::generate().expect("cid");
        store_a
            .create_conversation(CreateConversationInput {
                conversation_id: cid.clone(),
                session_id: sid,
                thread_id: None,
                provider_conversation_id: Some(native.into()),
                sharing_scope: ConversationSharingScope::FullConversationShared,
                started_at: ts,
            })
            .expect("conv");
        convs.push(cid);
    }

    let secret_res = store_a.capture_conversation_message(CaptureMessageInput {
        message_id: MessageId::generate().expect("mid"),
        conversation_id: convs[0].clone(),
        role: ConversationRole::Assistant,
        source_timestamp: Some(125),
        source_event_id: "evt_sec".into(),
        body: "token=ghp_1234567890abcdef1234567890abcdef1234".into(),
        completion: MessageCompletionState::Final,
        capture_method: CaptureMethod::StructuredStream,
        confidence: CaptureConfidence::Verified,
        captured_at: 125,
        agent_instance_id: Some(agy_1.clone()),
    });
    assert!(secret_res.is_err(), "secret must be blocked");

    store_a
        .capture_conversation_message(CaptureMessageInput {
            message_id: MessageId::generate().expect("mid"),
            conversation_id: convs[0].clone(),
            role: ConversationRole::Assistant,
            source_timestamp: Some(130),
            source_event_id: "evt_1".into(),
            body: "ALPHA_FROM_AGY_01".into(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: 130,
            agent_instance_id: Some(agy_1),
        })
        .expect("cap 1");
    store_a
        .capture_conversation_message(CaptureMessageInput {
            message_id: MessageId::generate().expect("mid"),
            conversation_id: convs[1].clone(),
            role: ConversationRole::Assistant,
            source_timestamp: Some(135),
            source_event_id: "evt_2".into(),
            body: "BETA_FROM_AGY_02".into(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: 135,
            agent_instance_id: Some(agy_2),
        })
        .expect("cap 2");

    let ro_a = ContextStore::open_read_only(&db_a, ws_a).expect("ro a");
    let resolved = ro_a
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex_1.clone(),
            prompt: "Agy 01 nói gì".into(),
            thread_id: None,
            now_ms: 200,
        })
        .expect("resolve");
    assert!(
        resolved
            .exact_messages
            .iter()
            .any(|m| m.body.contains("ALPHA_FROM_AGY_01"))
    );

    store_b
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("aid"),
            instance_id: codex_1.clone(),
            provider_id: ProviderId::parse("codex").expect("prov"),
            display_name: "Codex 01".into(),
            terminal_id: "term_b".into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::FullConversationShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: 100,
        })
        .expect("reg b");
    let res_b = store_b
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex_1,
            prompt: "Agy 01 nói gì".into(),
            thread_id: None,
            now_ms: 200,
        })
        .expect("resolve b");
    assert!(res_b.exact_messages.is_empty());
}
