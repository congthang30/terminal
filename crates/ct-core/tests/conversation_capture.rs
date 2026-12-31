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
