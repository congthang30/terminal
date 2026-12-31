#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    Actor, AgentId, AgentInstanceId, ContextStore, ConversationId, CreateTaskInput,
    DEFAULT_TASK_OFFER_TTL_MS, EntryKind, MessageId, OperationIdentity, ProviderId, PublishInput,
    SessionId, StoreConfig, TaskPriority, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, AppendRuntimeEvent, CaptureConfidence,
    CaptureMessageInput, CaptureMethod, ConversationRole, ConversationSharingScope,
    CreateConversationInput, EventVisibility, MessageCompletionState, NativeIdentityStatus,
    RegisterAgentInstance, SessionVerificationEvidence, StartSessionInput,
};
use tempfile::tempdir;

#[test]
fn m11_01_02_03_delta_pagination_v9_schema_and_message_event_ownership() {
    let dir = tempdir().expect("tmp");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("store");
    store.set_workspace_enabled(true).expect("enable");
    let t1 = store.create_thread("Thread 1").expect("t1");
    let t2 = store.create_thread("Thread 2").expect("t2");

    let ag_a = AgentInstanceId::generate().expect("a");
    let ag_b = AgentInstanceId::generate().expect("b");
    let ag_c = AgentInstanceId::generate().expect("c");
    for (inst, name, scope) in [
        (
            &ag_a,
            "Agy T1",
            AgentPermissionScope::FullConversationShared,
        ),
        (&ag_b, "Codex Reader", AgentPermissionScope::ThreadShared),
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

    // M11-01 reproducer: 40 FullConversationShared messages in T2 BEFORE T1 events!
    let sid_t2 = SessionId::parse("ses_t2_flood").expect("s2");
    let cid_t2 = ConversationId::parse("cv_t2_flood").expect("c2");
    store
        .start_runtime_session(StartSessionInput {
            session_id: sid_t2.clone(),
            instance_id: ag_c.clone(),
            provider_session_id: None,
            terminal_id: "t".into(),
            parent_session_id: None,
            current_thread_id: Some(t2.id.clone()),
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 110,
        })
        .expect("s2");
    store
        .verify_runtime_session(
            &sid_t2,
            SessionVerificationEvidence {
                provider_id: ProviderId::parse("codex").expect("p"),
                provider_session_id: "native-t2".into(),
                source_method: CaptureMethod::SessionFile,
                verified_at: 110,
            },
        )
        .expect("v2");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: cid_t2.clone(),
            session_id: sid_t2,
            provider_conversation_id: None,
            thread_id: Some(t2.id.clone()),
            sharing_scope: ConversationSharingScope::FullConversationShared,
            started_at: 110,
        })
        .expect("c2");
    for i in 0..40 {
        store
            .capture_conversation_message(CaptureMessageInput {
                message_id: MessageId::generate().expect("m"),
                conversation_id: cid_t2.clone(),
                role: ConversationRole::Assistant,
                source_timestamp: Some(120 + i),
                source_event_id: format!("t2-flood-{i}"),
                body: format!("flood {i}"),
                completion: MessageCompletionState::Final,
                capture_method: CaptureMethod::SessionFile,
                confidence: CaptureConfidence::Verified,
                captured_at: 120 + i,
                agent_instance_id: Some(ag_c.clone()),
            })
            .expect("msg");
    }

    // M11-03 reproducer: T1 conversation with runtime_session.current_thread_id == None!
    store
        .update_agent_thread(&ag_a, Some(&t1.id), 200)
        .expect("bind");
    let sid_t1 = SessionId::parse("ses_t1_null_thr").expect("s1");
    let cid_t1 = ConversationId::parse("cv_t1_valid").expect("c1");
    store
        .start_runtime_session(StartSessionInput {
            session_id: sid_t1.clone(),
            instance_id: ag_a.clone(),
            provider_session_id: None,
            terminal_id: "t".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 200,
        })
        .expect("s1");
    store
        .verify_runtime_session(
            &sid_t1,
            SessionVerificationEvidence {
                provider_id: ProviderId::parse("codex").expect("p"),
                provider_session_id: "native-t1".into(),
                source_method: CaptureMethod::SessionFile,
                verified_at: 200,
            },
        )
        .expect("v1");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: cid_t1.clone(),
            session_id: sid_t1,
            provider_conversation_id: None,
            thread_id: Some(t1.id.clone()),
            sharing_scope: ConversationSharingScope::ThreadShared,
            started_at: 200,
        })
        .expect("c1");
    for (idx, role) in [
        (0, ConversationRole::User),
        (1, ConversationRole::Assistant),
        (2, ConversationRole::Assistant),
    ] {
        store
            .capture_conversation_message(CaptureMessageInput {
                message_id: MessageId::generate().expect("m"),
                conversation_id: cid_t1.clone(),
                role,
                source_timestamp: Some(210 + idx),
                source_event_id: format!("t1-msg-{idx}"),
                body: format!("t1 message {idx}"),
                completion: MessageCompletionState::Final,
                capture_method: CaptureMethod::SessionFile,
                confidence: CaptureConfidence::Verified,
                captured_at: 210 + idx,
                agent_instance_id: Some(ag_a.clone()),
            })
            .expect("t1 msg");
    }

    // M11-02 reproducer: real Entry & Task events in v9 schema (`entry` + `agent_task`)
    let human = Actor::human("User");
    let pub_res = store
        .publish(
            &human,
            &OperationIdentity::mint_local().expect("op"),
            PublishInput {
                thread_id: t1.id.clone(),
                kind: EntryKind::Decision,
                body: "Body".into(),
                title: Some("D1".into()),
                summary: None,
                tags: Vec::new(),
                task_id: None,
                parents: Vec::new(),
                supersedes: None,
                details: None,
                source_turn: None,
                audience_principals: None,
                verification_status: None,
                allow_duplicate_intent: false,
            },
        )
        .expect("pub");
    store
        .append_runtime_event(AppendRuntimeEvent {
            aggregate_id: pub_res.entry_ref.id.to_string(),
            aggregate_revision: 1,
            actor_id: Some(ag_a.to_string()),
            session_id: None,
            event_type: "EntryPublished".into(),
            schema_version: 1,
            occurred_at: 250,
            correlation_id: None,
            causation_id: None,
            idempotency_key: Some("m11-entry-t1".into()),
            payload_json: "{}".into(),
            visibility: EventVisibility::ThreadShared,
        })
        .expect("ev entry");
    let task = store
        .create_task_draft(CreateTaskInput {
            thread_id: t1.id.clone(),
            parent_task_id: None,
            dedupe_key: None,
            source_principal: "codex-01".into(),
            target_principal: "agy-01".into(),
            target_instance: None,
            description: "T1 task".into(),
            priority: TaskPriority::Normal,
            context_refs: Vec::new(),
            artifact_refs: Vec::new(),
            expected_output: None,
            acceptance_criteria: None,
            offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
        })
        .expect("task");
    store
        .append_runtime_event(AppendRuntimeEvent {
            aggregate_id: task.id.to_string(),
            aggregate_revision: 1,
            actor_id: Some(ag_a.to_string()),
            session_id: None,
            event_type: "TaskCreated".into(),
            schema_version: 1,
            occurred_at: 260,
            correlation_id: None,
            causation_id: None,
            idempotency_key: Some("m11-task-t1".into()),
            payload_json: "{}".into(),
            visibility: EventVisibility::ThreadShared,
        })
        .expect("ev task");

    // Expected: 1 ConversationCreated + 1 UserMessageCaptured + 2 AssistantMessageCompleted + 1 EntryPublished + 1 TaskCreated = 6 events!
    // Verify EVERY page size (1, 2, 10, 32, 50, 100, 200) yields the EXACT same 6 events!
    let full = store
        .get_workspace_delta_for_thread(&ag_b, Some(&t1.id), 0, 200)
        .expect("full");
    assert_eq!(full.events.len(), 6, "got: {:?}", full.events);
    let expected_seqs: Vec<i64> = full.events.iter().map(|e| e.sequence).collect();

    for limit in [1usize, 2, 10, 32, 50, 100, 200] {
        let mut cursor = 0;
        let mut collected = Vec::new();
        loop {
            let page = store
                .get_workspace_delta_for_thread(&ag_b, Some(&t1.id), cursor, limit)
                .expect("page");
            for ev in &page.events {
                collected.push(ev.sequence);
            }
            if !page.has_more {
                break;
            }
            assert!(page.to_sequence > cursor, "cursor must advance");
            cursor = page.to_sequence;
        }
        assert_eq!(
            collected, expected_seqs,
            "limit={limit} pagination mismatch"
        );
    }
}
