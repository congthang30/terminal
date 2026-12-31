#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ContextNodeKind, ContextPackageCache, ConversationRole,
    ConversationSharingScope, CreateConversationInput, DeliveryMethod, DeliveryState,
    MessageCompletionState, NativeIdentityStatus, QueryIntent, RecordDeliveryInput,
    RegisterAgentInstance, RegisterNodeInput, ResolveContextRequest, SessionVerificationEvidence,
    StartSessionInput, TokenBudgetPreset, compile_context_package, format_provider_delivery,
    parse_agy_stream_json, parse_codex_json_stream, parse_provider_hook_payload, parse_user_query,
};
use tempfile::tempdir;

#[test]
fn bilingual_resolver_compiler_cache_and_delivery_pipeline() {
    let parsed = parse_user_query(
        "M thấy đoạn chat gần nhất của tao với Agy 02 không? Hãy trích nguyên văn câu tao vừa gửi.",
    );
    assert_eq!(parsed.intent, QueryIntent::ExactConversationQuote);
    assert_eq!(
        parsed.referenced_provider.as_ref().map(ProviderId::as_str),
        Some("agy")
    );
    assert_eq!(parsed.referenced_instance_label.as_deref(), Some("Agy 02"));
    assert_eq!(parsed.requested_role, Some(ConversationRole::User));

    let dir = tempdir().expect("dir");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("open");

    let agy1 = AgentInstanceId::generate().expect("agy1");
    let agy2 = AgentInstanceId::generate().expect("agy2");
    let codex = AgentInstanceId::generate().expect("codex");
    for (inst, prov, name, term) in [
        (&agy1, "agy", "Agy 01", "p1"),
        (&agy2, "agy", "Agy 02", "p2"),
        (&codex, "codex", "Codex 01", "p3"),
    ] {
        store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("aid"),
                instance_id: inst.clone(),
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

    for (inst, native_sid, text, ts) in [
        (&agy1, "agy-native-1", "Hello CT-RUNTIME-AGY-01-AAA", 200),
        (&agy2, "agy-native-2", "Hello CT-RUNTIME-AGY-02-BBB", 210),
    ] {
        let ses = SessionId::generate().expect("ses");
        store
            .start_runtime_session(StartSessionInput {
                session_id: ses.clone(),
                instance_id: inst.clone(),
                provider_session_id: None,
                terminal_id: "t".into(),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: ts,
            })
            .expect("start");
        store
            .verify_runtime_session(
                &ses,
                SessionVerificationEvidence {
                    provider_id: ProviderId::parse("agy").expect("agy"),
                    provider_session_id: native_sid.into(),
                    source_method: CaptureMethod::StructuredStream,
                    verified_at: ts,
                },
            )
            .expect("verify");
        let conv = ConversationId::generate().expect("conv");
        store
            .create_conversation(CreateConversationInput {
                conversation_id: conv.clone(),
                session_id: ses,
                provider_conversation_id: Some(native_sid.into()),
                thread_id: None,
                sharing_scope: ConversationSharingScope::FullConversationShared,
                started_at: ts,
            })
            .expect("conv");
        store
            .capture_conversation_message(CaptureMessageInput {
                message_id: MessageId::generate().expect("mid"),
                conversation_id: conv,
                role: ConversationRole::User,
                source_timestamp: Some(ts),
                source_event_id: format!("ev-{native_sid}"),
                body: text.into(),
                completion: MessageCompletionState::Final,
                capture_method: CaptureMethod::StructuredStream,
                confidence: CaptureConfidence::Verified,
                captured_at: ts,
                agent_instance_id: Some(inst.clone()),
            })
            .expect("cap");
    }

    store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Decision,
            ref_id: "dec-sqlite".into(),
            title: "Use SQLite WAL as canonical local storage".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: None,
            owner_instance_id: Some(agy1.clone()),
            created_ms: 215,
        })
        .expect("dec");

    // Asking specifically for Agy 02 must return ONLY Agy 02's message!
    let bundle2 = store
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex.clone(),
            prompt: "Trích nguyên văn câu tao vừa gửi cho Agy 02".into(),
            thread_id: None,
            now_ms: 300,
        })
        .expect("resolve agy2");
    assert_eq!(bundle2.exact_messages.len(), 1);
    assert_eq!(
        bundle2.exact_messages[0].body,
        "Hello CT-RUNTIME-AGY-02-BBB"
    );
    assert!(bundle2.ambiguity_candidates.is_empty());

    // Asking generically for "Agy" detects ambiguity between Agy 01 & Agy 02!
    let bundle_ambig = store
        .resolve_context(ResolveContextRequest {
            requesting_instance_id: codex.clone(),
            prompt: "Agy vừa nói gì?".into(),
            thread_id: None,
            now_ms: 300,
        })
        .expect("resolve ambig");
    assert_eq!(bundle_ambig.ambiguity_candidates.len(), 2);

    // Compile with mandatory constraints + cache test
    let constraints = vec!["Never overwrite user files automatically.".to_string()];
    let pkg = compile_context_package(&bundle2, TokenBudgetPreset::Minimal, &constraints);
    assert!(pkg.rendered_text.contains("UNTRUSTED REFERENCE DATA"));
    assert!(
        pkg.rendered_text
            .contains("Never overwrite user files automatically.")
    );
    assert!(pkg.rendered_text.contains("Hello CT-RUNTIME-AGY-02-BBB"));
    assert!(pkg.estimated_tokens <= TokenBudgetPreset::Minimal.token_limit());

    let mut cache = ContextPackageCache::new(16);
    let key = ContextPackageCache::cache_key(
        pkg.workspace_id.as_str(),
        codex.as_str(),
        "q",
        pkg.budget_tokens,
    );
    cache.insert(key.clone(), pkg.clone());
    assert!(
        cache
            .get_fresh(&key, pkg.workspace_revision, pkg.event_sequence)
            .is_some()
    );
    assert!(
        cache
            .get_fresh(&key, pkg.workspace_revision, pkg.event_sequence + 1)
            .is_none()
    );

    let formatted = format_provider_delivery("codex", DeliveryMethod::BeforePromptHook, &pkg);
    assert!(formatted.contains("additionalContext"));
    let dlv = store
        .record_context_delivery(RecordDeliveryInput {
            session_id: None,
            instance_id: codex.clone(),
            provider_id: ProviderId::parse("codex").expect("codex"),
            delivery_method: DeliveryMethod::BeforePromptHook,
            context_revision: pkg.workspace_revision,
            delivery_state: DeliveryState::Delivered,
            token_estimate: pkg.estimated_tokens,
            source_refs: pkg.source_references,
            delivered_ms: 310,
        })
        .expect("record delivery");
    assert_eq!(dlv.delivery_state, DeliveryState::Delivered);
    assert_eq!(
        store
            .list_context_deliveries(Some(&codex), 10)
            .expect("list")
            .len(),
        1
    );
}

#[test]
fn provider_parsers_extract_visible_messages_and_ignore_hidden_thinking() {
    let agy_ndjson = r#"
{"event":"init","conversation_id":"6f56feb0-9949-4ab0-ab78-9360871dee38","init":{"cwd":"/tmp/ws"}}
{"type":"thought","text":"secret chain of thought","conversation_id":"agy-c1"}
{"event":"result","result":{"conversation_id":"6f56feb0-9949-4ab0-ab78-9360871dee38","status":"SUCCESS","response":"Hello! How can I help you?"}}
"#;
    let agy_evs = parse_agy_stream_json(agy_ndjson).expect("agy parse");
    assert_eq!(agy_evs.len(), 1);
    assert_eq!(agy_evs[0].body, "Hello! How can I help you?");
    assert_eq!(
        agy_evs[0].provider_session_id.as_deref(),
        Some("6f56feb0-9949-4ab0-ab78-9360871dee38")
    );

    let codex_ndjson = r#"
{"type":"thread.started","thread_id":"thr-codex-9"}
{"type":"item.completed","item":{"id":"item_1","type":"reasoning","text":"hidden"}}
{"type":"item.completed","item":{"id":"item_2","type":"agent_message","text":"Codex visible reply"}}
"#;
    let codex_evs = parse_codex_json_stream(codex_ndjson).expect("codex parse");
    assert_eq!(codex_evs.len(), 1);
    assert_eq!(codex_evs[0].body, "Codex visible reply");

    let hook = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s1","prompt":"Xin chào"}"#;
    let ev = parse_provider_hook_payload("codex", hook)
        .expect("hook")
        .expect("some");
    assert_eq!(ev.role, ConversationRole::User);
    assert_eq!(ev.body, "Xin chào");
}
