#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::fs;

use ct_core::context::{
    AcquireClaimInput, Actor, AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId,
    ProviderId, SessionId, StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AckValidationStatus, AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence,
    CaptureMessageInput, CaptureMethod, ContextFreshnessState, ContextNodeKind,
    ContextRelationKind, ConversationRole, ConversationSharingScope, CreateConversationInput,
    DeliveryMethod, DeliveryState, EventVisibility, EvidenceState, MessageCompletionState,
    NativeIdentityStatus, ProjectionConfig, RecordAcknowledgementInput, RecordDeliveryInput,
    RecordTestEvidenceInput, RegisterAgentInstance, RegisterEdgeInput, RegisterNodeInput,
    RuntimeEventBus, RuntimeSyncNotice, StartSessionInput, WorkspaceConflictKind,
    generate_shared_context_projections,
};
use tempfile::tempdir;

#[test]
fn r21_r24_sync_conflicts_verification_and_safe_projections() {
    let dir = tempdir().expect("dir");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("open");
    let thread = store.create_thread("Collaboration").expect("thread");

    let agy = AgentInstanceId::generate().expect("agy");
    let codex = AgentInstanceId::generate().expect("codex");
    for (inst, prov, name) in [(&agy, "agy", "Agy 01"), (&codex, "codex", "Codex 01")] {
        store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("aid"),
                instance_id: inst.clone(),
                provider_id: ProviderId::parse(prov).expect("prov"),
                display_name: name.into(),
                terminal_id: "p".into(),
                capabilities: Vec::new(),
                permission_scope: AgentPermissionScope::WorkspaceShared,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms: 100,
            })
            .expect("reg");
    }

    // R21 Event bus backpressure & SQLite delta recovery
    let bus = RuntimeEventBus::new(16);
    let rx = bus.subscribe("sub-codex");
    for seq in 1..=20 {
        let _ = bus.publish(RuntimeSyncNotice {
            workspace_id: ws.clone(),
            event_sequence: seq,
            workspace_revision: 1,
            event_type: "TestNotice".into(),
            visibility: EventVisibility::WorkspaceShared,
        });
    }
    assert_eq!(rx.try_iter().count(), 16);

    // Register a requirement + conflicting decisions
    let req = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Requirement,
            ref_id: "req-auth-1".into(),
            title: "Require centralized permission check".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: Some(thread.id.clone()),
            owner_instance_id: Some(agy.clone()),
            created_ms: 110,
        })
        .expect("req");
    let d1 = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Decision,
            ref_id: "dec-a".into(),
            title: "Use approach A".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: Some(thread.id.clone()),
            owner_instance_id: Some(agy.clone()),
            created_ms: 111,
        })
        .expect("d1");
    let d2 = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Decision,
            ref_id: "dec-b".into(),
            title: "Use approach B".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: Some(thread.id.clone()),
            owner_instance_id: Some(codex.clone()),
            created_ms: 112,
        })
        .expect("d2");
    store
        .register_context_edge(RegisterEdgeInput {
            from_node_id: d1.node_id.clone(),
            to_node_id: d2.node_id.clone(),
            relation_kind: ContextRelationKind::ConflictsWith,
            evidence_ref: None,
            created_ms: 113,
        })
        .expect("conflict edge");

    // R22 Overlapping file claims across worktrees & expiration
    let now = store.now_ms();
    let c1 = store
        .acquire_file_claim_as(
            &Actor::human("agy-01"),
            AcquireClaimInput {
                thread_id: thread.id.clone(),
                worktree_key: "wt-main".into(),
                rel_path: "src/main.rs".into(),
                owner_principal: "agy-01".into(),
                task_id: None,
                ttl_ms: 10_000,
            },
        )
        .expect("claim 1");
    assert!(c1.is_ok());
    let c2 = store
        .acquire_file_claim_as(
            &Actor::human("codex-01"),
            AcquireClaimInput {
                thread_id: thread.id.clone(),
                worktree_key: "wt-feature".into(),
                rel_path: "src/main.rs".into(),
                owner_principal: "codex-01".into(),
                task_id: None,
                ttl_ms: 10_000,
            },
        )
        .expect("claim 2");
    assert!(c2.is_ok());

    // R23 Test evidence & stale invalidation + context acknowledgement validation
    let tst = store
        .record_test_evidence(RecordTestEvidenceInput {
            thread_id: Some(thread.id.clone()),
            command_label: "cargo test".into(),
            exit_code: 0,
            git_head: Some("abc111".into()),
            tree_hash: Some("tree-v1".into()),
            summary: "all tests passed".into(),
            executed_ms: 120,
        })
        .expect("test ev");
    assert_eq!(tst.evidence_state, EvidenceState::TestVerified);
    assert_eq!(
        store
            .invalidate_stale_tests(Some("abc222"), "tree-v2", 125)
            .expect("invalidate"),
        1
    );

    let conflicts = store
        .detect_workspace_conflicts(Some(&thread.id), now)
        .expect("conflicts");
    assert!(
        conflicts
            .iter()
            .any(|c| c.kind == WorkspaceConflictKind::OverlappingFileClaim)
    );
    assert!(
        conflicts
            .iter()
            .any(|c| c.kind == WorkspaceConflictKind::ConflictingDecision)
    );
    assert!(
        conflicts
            .iter()
            .any(|c| c.kind == WorkspaceConflictKind::StaleTestEvidence)
    );
    assert_eq!(
        store
            .expire_stale_file_claims(now + 15_000)
            .expect("expire"),
        2
    );

    let ws_rev = store.workspace_state().expect("ws").current_revision;
    let dlv = store
        .record_context_delivery(RecordDeliveryInput {
            session_id: None,
            instance_id: codex.clone(),
            provider_id: ProviderId::parse("codex").expect("codex"),
            delivery_method: DeliveryMethod::LocalHelper,
            context_revision: ws_rev,
            delivery_state: DeliveryState::Delivered,
            token_estimate: 120,
            source_refs: vec![req.ref_id.clone()],
            delivered_ms: 130,
        })
        .expect("dlv");
    // Missing requirement produces Warning!
    let ack = store
        .record_context_acknowledgement(RecordAcknowledgementInput {
            delivery_id: dlv.delivery_id,
            instance_id: codex.clone(),
            context_revision: ws_rev,
            understood_objective: "Implement feature".into(),
            requirement_ids: Vec::new(),
            constraints: Vec::new(),
            intended_files: vec!["src/main.rs".into()],
            missing_context: Vec::new(),
            acked_ms: 135,
        })
        .expect("ack");
    assert_eq!(ack.validation_status, AckValidationStatus::Warning);
    assert!(!ack.validation_issues.is_empty());

    let freshness = store.check_context_freshness(&codex).expect("freshness");
    assert_eq!(freshness.state, ContextFreshnessState::Fresh);
    let delta = store.get_workspace_delta(&codex, 0, 50).expect("delta");
    assert!(!delta.events.is_empty());

    // R24 Projections: private conversation must NEVER leak into .ct-context/!
    let priv_ses = SessionId::generate().expect("ps");
    store
        .start_runtime_session(StartSessionInput {
            session_id: priv_ses.clone(),
            instance_id: agy.clone(),
            provider_session_id: None,
            terminal_id: "p".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 140,
        })
        .expect("ps");
    let priv_conv = ConversationId::generate().expect("pc");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: priv_conv.clone(),
            session_id: priv_ses,
            provider_conversation_id: None,
            thread_id: None,
            sharing_scope: ConversationSharingScope::Private,
            started_at: 141,
        })
        .expect("pc");
    store
        .capture_conversation_message(CaptureMessageInput {
            message_id: MessageId::generate().expect("pm"),
            conversation_id: priv_conv,
            role: ConversationRole::User,
            source_timestamp: Some(142),
            source_event_id: "priv-ev-1".into(),
            body: "PRIVATE_SECRET_MARKER_NEVER_EXPORT".into(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::UserEntry,
            confidence: CaptureConfidence::High,
            captured_at: 142,
            agent_instance_id: Some(agy),
        })
        .expect("cap priv");

    let cfg = ProjectionConfig::for_workspace_root(dir.path());
    let first_run = generate_shared_context_projections(&store, &cfg).expect("proj 1");
    assert!(first_run.files_written >= 7);
    let second_run = generate_shared_context_projections(&store, &cfg).expect("proj 2");
    assert_eq!(second_run.files_written, 0);
    assert!(second_run.files_skipped_unchanged >= 7);

    // Ensure private marker NEVER appears in any generated file
    let all_text = fs::read_to_string(cfg.output_dir.join("WORKSPACE.md")).expect("ws md")
        + &fs::read_to_string(cfg.output_dir.join("ACTIVITY.md")).expect("act md")
        + &fs::read_to_string(cfg.output_dir.join("INDEX.json")).expect("idx");
    assert!(!all_text.contains("PRIVATE_SECRET_MARKER_NEVER_EXPORT"));

    // User-managed file without marker must NOT be overwritten
    fs::write(cfg.output_dir.join("DECISIONS.md"), "# User managed\n").expect("user file");
    assert!(generate_shared_context_projections(&store, &cfg).is_err());
}
