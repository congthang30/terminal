#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ProviderId, SessionId, StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ConversationRole, ConversationSharingScope, CreateConversationInput,
    MessageCompletionState, NativeIdentityStatus, RegisterAgentInstance, StartSessionInput,
};
use tempfile::tempdir;

fn private_session(store: &mut ContextStore) -> (AgentInstanceId, SessionId) {
    let instance_id = AgentInstanceId::generate().expect("instance id");
    let session_id = SessionId::generate().expect("session id");
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("agent id"),
            instance_id: instance_id.clone(),
            provider_id: ProviderId::parse("agy").expect("provider"),
            display_name: "Agy test".into(),
            terminal_id: "synthetic-pane".into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::WorkspaceShared,
            runtime_status: AgentRuntimeStatus::Starting,
            now_ms: 100,
        })
        .expect("register instance");
    store
        .start_runtime_session(StartSessionInput {
            session_id: session_id.clone(),
            instance_id: instance_id.clone(),
            provider_session_id: None,
            terminal_id: "synthetic-pane".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 100,
        })
        .expect("start unverified synthetic session");
    (instance_id, session_id)
}

#[test]
fn exact_unicode_capture_is_ordered_revisioned_and_idempotent() {
    let directory = tempdir().expect("temporary workspace directory");
    let workspace_id = WorkspaceId::generate().expect("workspace id");
    let mut store = ContextStore::open(
        &directory.path().join("context.sqlite"),
        StoreConfig::for_app(workspace_id),
    )
    .expect("open store");
    let (instance_id, session_id) = private_session(&mut store);
    let conversation_id = ct_core::context::ConversationId::generate().expect("conversation id");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: conversation_id.clone(),
            session_id: session_id.clone(),
            provider_conversation_id: Some("synthetic-conv-01".into()),
            thread_id: None,
            sharing_scope: ConversationSharingScope::Private,
            started_at: 101,
        })
        .expect("create private synthetic conversation");

    let message_id = ct_core::context::MessageId::generate().expect("message id");
    let partial = CaptureMessageInput {
        message_id: message_id.clone(),
        conversation_id: conversation_id.clone(),
        role: ConversationRole::Assistant,
        source_timestamp: Some(102),
        source_event_id: "synthetic-event-partial".into(),
        body: "Xin chào, mình đang".into(),
        completion: MessageCompletionState::Partial,
        capture_method: CaptureMethod::StructuredStream,
        confidence: CaptureConfidence::High,
        captured_at: 102,
        agent_instance_id: Some(instance_id.clone()),
    };
    let first = store
        .capture_conversation_message(partial)
        .expect("capture partial");
    assert_eq!(first.sequence, 0);
    assert_eq!(first.revision, 1);
    assert_eq!(first.completion, MessageCompletionState::Partial);
    assert!(!first.was_duplicate);

    let final_input = CaptureMessageInput {
        message_id: message_id.clone(),
        conversation_id: conversation_id.clone(),
        role: ConversationRole::Assistant,
        source_timestamp: Some(102),
        source_event_id: "synthetic-event-final".into(),
        body: "Xin chào, mình đang giúp bạn nhé. 🖐️".into(),
        completion: MessageCompletionState::Final,
        capture_method: CaptureMethod::StructuredStream,
        confidence: CaptureConfidence::Verified,
        captured_at: 103,
        agent_instance_id: Some(instance_id),
    };
    let final_record = store
        .capture_conversation_message(final_input.clone())
        .expect("capture final");
    assert_eq!(final_record.revision, 2);
    assert_eq!(final_record.body, "Xin chào, mình đang giúp bạn nhé. 🖐️");
    assert_eq!(final_record.completion, MessageCompletionState::Final);
    let late_partial = CaptureMessageInput {
        message_id: message_id.clone(),
        conversation_id: conversation_id.clone(),
        role: ConversationRole::Assistant,
        source_timestamp: Some(102),
        source_event_id: "synthetic-event-late-partial".into(),
        body: "Xin chào".into(),
        completion: MessageCompletionState::Partial,
        capture_method: CaptureMethod::StructuredStream,
        confidence: CaptureConfidence::High,
        captured_at: 104,
        agent_instance_id: None,
    };
    assert!(store.capture_conversation_message(late_partial).is_err());
    let duplicate = store
        .capture_conversation_message(final_input)
        .expect("idempotent replay");
    assert!(duplicate.was_duplicate);
    assert_eq!(duplicate.revision, 2);
    drop(store);
    let events = rusqlite::Connection::open(directory.path().join("context.sqlite"))
        .expect("inspect durable event store");
    let event_count: i64 = events
        .query_row("SELECT COUNT(*) FROM runtime_event", [], |row| row.get(0))
        .expect("count committed events");
    let body_copies: i64 = events
        .query_row(
            "SELECT COUNT(*) FROM runtime_event WHERE payload_json LIKE '%mình đang giúp bạn nhé%'",
            [],
            |row| row.get(0),
        )
        .expect("event payload body check");
    assert_eq!(event_count, 3);
    assert_eq!(body_copies, 0);
}

#[test]
fn unverified_session_cannot_create_shared_conversation_and_secret_is_rejected() {
    let mut store = ContextStore::open_in_memory(StoreConfig::for_app(
        WorkspaceId::generate().expect("workspace id"),
    ))
    .expect("open store");
    let (_, session_id) = private_session(&mut store);
    let shared = store.create_conversation(CreateConversationInput {
        conversation_id: ct_core::context::ConversationId::generate().expect("conversation id"),
        session_id: session_id.clone(),
        provider_conversation_id: None,
        thread_id: None,
        sharing_scope: ConversationSharingScope::FullConversationShared,
        started_at: 101,
    });
    assert!(shared.is_err());

    let conversation_id = ct_core::context::ConversationId::generate().expect("conversation id");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: conversation_id.clone(),
            session_id,
            provider_conversation_id: None,
            thread_id: None,
            sharing_scope: ConversationSharingScope::Private,
            started_at: 101,
        })
        .expect("private conversation");
    let result = store.capture_conversation_message(CaptureMessageInput {
        message_id: ct_core::context::MessageId::generate().expect("message id"),
        conversation_id,
        role: ConversationRole::User,
        source_timestamp: None,
        source_event_id: "synthetic-secret".into(),
        body: "api_key=abcdefghijklmnopqrstuvwxyz".into(),
        completion: MessageCompletionState::Final,
        capture_method: CaptureMethod::UserEntry,
        confidence: CaptureConfidence::Verified,
        captured_at: 102,
        agent_instance_id: None,
    });
    assert!(result.is_err());
}

#[test]
fn runtime_retrieves_exact_shared_conversation_without_mcp() {
    use ct_core::shared_runtime::ReadConversationInput;
    use rusqlite::Connection;

    let directory = tempdir().expect("temporary workspace directory");
    let db_path = directory.path().join("context.sqlite");
    let workspace_id = WorkspaceId::generate().expect("workspace id");
    let owner_id = AgentInstanceId::generate().expect("owner instance id");
    let reader_id = AgentInstanceId::generate().expect("reader instance id");
    let session_id = SessionId::generate().expect("session id");
    let conversation_id = ct_core::context::ConversationId::generate().expect("conversation id");
    {
        let mut store = ContextStore::open(&db_path, StoreConfig::for_app(workspace_id.clone()))
            .expect("open store");
        for (instance_id, provider, display) in [
            (owner_id.clone(), "agy", "Agy 01"),
            (reader_id.clone(), "codex", "Codex 01"),
        ] {
            store
                .register_agent_instance(RegisterAgentInstance {
                    agent_id: AgentId::generate().expect("agent id"),
                    instance_id,
                    provider_id: ProviderId::parse(provider).expect("provider"),
                    display_name: display.into(),
                    terminal_id: display.into(),
                    capabilities: Vec::new(),
                    permission_scope: AgentPermissionScope::FullConversationShared,
                    runtime_status: AgentRuntimeStatus::Active,
                    now_ms: 200,
                })
                .expect("register agent instance");
        }
        store
            .start_runtime_session(StartSessionInput {
                session_id: session_id.clone(),
                instance_id: owner_id.clone(),
                provider_session_id: Some("synthetic-agy-session".into()),
                terminal_id: "Agy 01".into(),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: 201,
            })
            .expect("start test session");
    }

    let verification_fixture = Connection::open(&db_path).expect("open fixture db");
    verification_fixture
        .execute(
            "UPDATE runtime_session SET native_identity_status='verified' WHERE session_id=?1",
            rusqlite::params![session_id.as_str()],
        )
        .expect("model provider evidence in synthetic test only");
    drop(verification_fixture);

    let mut store = ContextStore::open(&db_path, StoreConfig::for_adapter(workspace_id.clone()))
        .expect("reopen store without MCP");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: conversation_id.clone(),
            session_id: session_id.clone(),
            provider_conversation_id: Some("synthetic-agy-conversation".into()),
            thread_id: None,
            sharing_scope: ConversationSharingScope::FullConversationShared,
            started_at: 202,
        })
        .expect("create explicitly shared conversation");
    let message_id = ct_core::context::MessageId::generate().expect("message id");
    store
        .capture_conversation_message(CaptureMessageInput {
            message_id,
            conversation_id: conversation_id.clone(),
            role: ConversationRole::User,
            source_timestamp: Some(203),
            source_event_id: "synthetic-user-event".into(),
            body: "M thấy đoạn chat t với Agy không?".into(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: 203,
            agent_instance_id: Some(owner_id),
        })
        .expect("persist exact synthetic message");
    let page = store
        .read_conversation_messages(ReadConversationInput {
            conversation_id,
            requesting_instance_id: reader_id,
            offset: 0,
            limit: 10,
        })
        .expect("Codex reads shared message through runtime");
    assert_eq!(page.session_id, session_id);
    assert_eq!(page.total_messages, 1);
    assert_eq!(page.messages[0].role, ConversationRole::User);
    assert_eq!(page.messages[0].source_timestamp, Some(203));
    assert_eq!(page.messages[0].body, "M thấy đoạn chat t với Agy không?");
}
