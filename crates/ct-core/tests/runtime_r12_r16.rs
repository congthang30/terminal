#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ConversationListFilter, ConversationRole, ConversationSearchQuery,
    ConversationSharingScope, CreateConversationInput, EventVisibility, ForkSessionInput,
    LastMessagesQuery, LatestMessageQuery, MessageCompletionState, NativeIdentityStatus,
    RegisterAgentInstance, RuntimeConfig, SessionVerificationEvidence, SharedStateRuntime,
    StartSessionInput,
};
use tempfile::tempdir;

#[test]
fn runtime_operates_with_mcp_disabled_and_reports_health() {
    let dir = tempdir().expect("temp dir");
    let sock = dir.path().join("bootstrap.sock");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws id");
    let rt = SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: false })
        .expect("runtime init");
    assert!(!rt.is_mcp_enabled());
    rt.enable_workspace(&ws, &db).expect("enable ws");
    assert!(!rt.is_ipc_running());
    let health = rt.health_report(&ws, &db).expect("health");
    assert!(health.workspace_enabled);
    assert!(!health.mcp_enabled);
    assert!(!health.ipc_running);
    assert!(health.is_sqlite_integrity_ok);
    assert_eq!(health.schema_version, 9);
    rt.shutdown();
}

#[test]
fn r13_r16_verify_fork_search_revoke_delete_and_replay() {
    let dir = tempdir().expect("temp dir");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws id");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("open");
    let agy_inst = AgentInstanceId::generate().expect("agy inst");
    let codex_inst = AgentInstanceId::generate().expect("codex inst");
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("agy agent"),
            instance_id: agy_inst.clone(),
            provider_id: ProviderId::parse("agy").expect("agy"),
            display_name: "Agy 01".into(),
            terminal_id: "pane-agy-1".into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::FullConversationShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: 100,
        })
        .expect("register agy");
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("codex agent"),
            instance_id: codex_inst.clone(),
            provider_id: ProviderId::parse("codex").expect("codex"),
            display_name: "Codex 01".into(),
            terminal_id: "pane-codex-1".into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::FullConversationShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: 101,
        })
        .expect("register codex");
    assert_eq!(store.list_agent_instances().expect("list").len(), 2);

    let ses = SessionId::generate().expect("ses");
    store
        .start_runtime_session(StartSessionInput {
            session_id: ses.clone(),
            instance_id: agy_inst.clone(),
            provider_session_id: None,
            terminal_id: "pane-agy-1".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 102,
        })
        .expect("start ses");
    let verified = store
        .verify_runtime_session(
            &ses,
            SessionVerificationEvidence {
                provider_id: ProviderId::parse("agy").expect("agy"),
                provider_session_id: "agy-native-123".into(),
                source_method: CaptureMethod::StructuredStream,
                verified_at: 103,
            },
        )
        .expect("verify ses");
    assert_eq!(verified.identity_status, NativeIdentityStatus::Verified);

    let conv = ConversationId::generate().expect("conv");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: conv.clone(),
            session_id: ses.clone(),
            provider_conversation_id: Some("agy-conv-1".into()),
            thread_id: None,
            sharing_scope: ConversationSharingScope::FullConversationShared,
            started_at: 104,
        })
        .expect("create conv");
    let msg1 = MessageId::generate().expect("m1");
    let msg2 = MessageId::generate().expect("m2");
    store
        .capture_conversation_message(CaptureMessageInput {
            message_id: msg1.clone(),
            conversation_id: conv.clone(),
            role: ConversationRole::User,
            source_timestamp: Some(105),
            source_event_id: "ev-1".into(),
            body: "Phân tích lỗi tracking bàn tay trên đường ống Đặng".into(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: 105,
            agent_instance_id: Some(agy_inst.clone()),
        })
        .expect("cap m1");
    store
        .capture_conversation_message(CaptureMessageInput {
            message_id: msg2.clone(),
            conversation_id: conv.clone(),
            role: ConversationRole::Assistant,
            source_timestamp: Some(106),
            source_event_id: "ev-2".into(),
            body: "Đã tìm thấy nguyên nhân mất điểm mốc tay ở frame drop.".into(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: 106,
            agent_instance_id: Some(agy_inst.clone()),
        })
        .expect("cap m2");

    let latest_user = store
        .get_latest_message(LatestMessageQuery {
            requesting_instance_id: codex_inst.clone(),
            provider_id: Some(ProviderId::parse("agy").expect("agy")),
            owner_instance_id: None,
            thread_id: None,
            role: Some(ConversationRole::User),
            completed_only: true,
        })
        .expect("latest user")
        .expect("found");
    assert_eq!(latest_user.message_id, msg1);
    assert!(latest_user.body.contains("tracking bàn tay"));

    let hits = store
        .search_conversation_messages(ConversationSearchQuery {
            requesting_instance_id: codex_inst.clone(),
            query: "ban tay dang".into(),
            exact_phrase: false,
            provider_id: None,
            owner_instance_id: None,
            thread_id: None,
            role: None,
            since_ms: None,
            until_ms: None,
            limit: 10,
        })
        .expect("vietnamese fts");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].message.message_id, msg1);

    let last_two = store
        .get_last_n_messages(LastMessagesQuery {
            requesting_instance_id: codex_inst.clone(),
            conversation_id: Some(conv.clone()),
            provider_id: None,
            owner_instance_id: None,
            thread_id: None,
            role: None,
            completed_only: true,
            limit: 10,
        })
        .expect("last n");
    assert_eq!(last_two.len(), 2);
    assert_eq!(last_two[0].message_id, msg1);
    assert_eq!(last_two[1].message_id, msg2);

    // Revoke Codex permission -> subsequent retrieval & search denied/empty!
    store
        .update_agent_permission_scope(&codex_inst, AgentPermissionScope::Private, 200)
        .expect("revoke");
    assert!(store.get_message_by_id(&msg1, &codex_inst).is_err());
    let revoked_hits = store
        .search_conversation_messages(ConversationSearchQuery {
            requesting_instance_id: codex_inst.clone(),
            query: "tracking".into(),
            exact_phrase: false,
            provider_id: None,
            owner_instance_id: None,
            thread_id: None,
            role: None,
            since_ms: None,
            until_ms: None,
            limit: 10,
        })
        .expect("revoked search");
    assert!(revoked_hits.is_empty());

    // Fork session & orphan cleanup
    let forked = store
        .fork_runtime_session(ForkSessionInput {
            parent_session_id: ses.clone(),
            new_session_id: SessionId::generate().expect("fork ses"),
            terminal_id: "pane-agy-fork".into(),
            provider_session_id: Some("agy-native-fork".into()),
            started_at: 210,
        })
        .expect("fork");
    assert_eq!(forked.parent_session_id, Some(ses));
    assert_eq!(forked.identity_status, NativeIdentityStatus::Unverified);

    // Delete conversation & rebuild FTS -> never reappears!
    assert!(
        store
            .delete_conversation(&conv, Some(&agy_inst), 220)
            .expect("delete conv")
    );
    assert_eq!(
        store.rebuild_conversation_search_index().expect("rebuild"),
        0
    );
    assert!(
        store
            .list_authorized_conversations(ConversationListFilter {
                requesting_instance_id: agy_inst.clone(),
                provider_id: None,
                owner_instance_id: None,
                thread_id: None,
                since_ms: None,
                until_ms: None,
                limit: 10,
                offset: 0,
            })
            .expect("list after delete")
            .is_empty()
    );

    // Event replay & checkpoints
    let events = store
        .read_runtime_events_since(
            0,
            50,
            Some(&[
                EventVisibility::WorkspaceShared,
                EventVisibility::FullConversationShared,
            ]),
        )
        .expect("replay");
    assert!(events.len() >= 4);
    let last_seq = events.last().expect("last").sequence;
    store
        .save_runtime_checkpoint("sync-worker", last_seq, 230)
        .expect("save cp");
    let cp = store
        .get_runtime_checkpoint("sync-worker")
        .expect("get cp")
        .expect("some");
    assert_eq!(cp.last_sequence, last_seq);
    store
        .record_failed_runtime_event(
            Some(&events[0].event_id),
            "sync-worker",
            "transient err",
            231,
        )
        .expect("failed event");
    assert_eq!(
        store
            .list_failed_runtime_events(true, 10)
            .expect("list failed")
            .len(),
        1
    );
    assert_eq!(store.cleanup_orphan_sessions(250, 300).expect("cleanup"), 1);
}
