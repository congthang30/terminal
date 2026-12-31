#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    ContextStore, ProviderId, RuntimeConfig, SharedStateRuntime, StoreConfig, WorkspaceId,
};
use tempfile::tempdir;

#[test]
fn m12_01_durable_grant_revocation_recovers_after_db_outage_without_revoking_new_generation() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let db = dir.path().join("context.sqlite");
    let db_bak = dir.path().join("context.sqlite.saved");
    let ws = WorkspaceId::generate().expect("ws");

    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("store");
    store.set_workspace_enabled(true).expect("enable");
    let thr = store.create_thread("RevokeRecovery").expect("thr");
    drop(store);

    let rt =
        SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: true }).expect("rt");
    rt.enable_workspace(&ws, &db).expect("enable");
    let (gen1, gid1) = rt
        .register_managed_pane_cas(
            "ws:pane-rec".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws, &db, &thr.id, "Codex Gen1".into())),
            None,
        )
        .expect("bind gen1");
    let gid1 = gid1.expect("gid1");

    // 1. Temporarily move DB aside & block path with a directory to simulate DB outage
    rt.shutdown();
    std::fs::rename(&db, &db_bak).expect("move db aside");
    std::fs::create_dir(&db).expect("dir blocking db");

    // 2. Unregister pane during DB outage -> MUST fail (false) and retain pending revocation!
    let first = rt.unregister_managed_pane_cas("ws:pane-rec", Some(gen1.0));
    assert!(!first, "must return false when SQLite revoke fails");
    assert_eq!(rt.pending_revocation_count(), 1);

    // 3. Restore original DB with all data intact
    std::fs::remove_dir(&db).expect("rm blocker dir");
    std::fs::rename(&db_bak, &db).expect("restore original db");

    // 4. Register a NEW generation grant on the same pane_id after DB recovery
    let (_, gid2) = rt
        .register_managed_pane_cas(
            "ws:pane-rec".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws, &db, &thr.id, "Codex Gen2".into())),
            None,
        )
        .expect("bind gen2");
    let gid2 = gid2.expect("gid2");
    assert_ne!(gid1, gid2);

    // 5. Stale CAS generation MUST still be rejected (same_gen == false)
    let same_gen = rt.unregister_managed_pane_cas("ws:pane-rec", Some(gen1.0));
    assert!(!same_gen, "stale CAS generation must be rejected");

    // 6. Reconcile pending revocations -> revokes ONLY old gid1, leaves new gid2 ACTIVE!
    rt.reconcile_pending_revocations().expect("reconcile");
    assert_eq!(rt.pending_revocation_count(), 0);
    let (g1_active, g2_active) = rt
        .run_on_workspace(&ws, &db, 256, move |s| {
            let active = s.list_active_grants()?;
            Ok((
                active.iter().any(|g| g.id == gid1),
                active.iter().any(|g| g.id == gid2),
            ))
        })
        .expect("check grants");
    assert!(
        !g1_active,
        "original grant gid1 must be revoked after recovery"
    );
    assert!(
        g2_active,
        "new generation grant gid2 must NOT be revoked by old retry"
    );

    // 7. Workspace teardown outage + recovery
    rt.shutdown();
    std::fs::rename(&db, &db_bak).expect("move aside 2");
    std::fs::create_dir(&db).expect("block 2");
    rt.unregister_workspace_panes("ws:");
    assert_eq!(rt.pending_revocation_count(), 1);
    std::fs::remove_dir(&db).expect("rm block 2");
    std::fs::rename(&db_bak, &db).expect("restore 2");
    rt.reconcile_pending_revocations().expect("reconcile ws");
    assert_eq!(rt.pending_revocation_count(), 0);
    let active_after_ws = rt
        .run_on_workspace(&ws, &db, 256, |s| Ok(s.list_active_grants()?.len()))
        .expect("count");
    assert_eq!(
        active_after_ws, 0,
        "workspace teardown grant must be revoked after recovery"
    );
}

#[test]
fn m12_02_message_deleted_and_conversation_deleted_respect_thread_and_visibility() {
    use ct_core::context::{AgentId, AgentInstanceId, ConversationId, MessageId, SessionId};
    use ct_core::shared_runtime::{
        AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
        CaptureMethod, ConversationRole, ConversationSharingScope, CreateConversationInput,
        MessageCompletionState, NativeIdentityStatus, RegisterAgentInstance,
        SessionVerificationEvidence, StartSessionInput,
    };
    let dir = tempdir().expect("tmp");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("store");
    store.set_workspace_enabled(true).expect("enable");
    let t1 = store.create_thread("T1").expect("t1");
    let t2 = store.create_thread("T2").expect("t2");

    let ag_owner = AgentInstanceId::generate().expect("owner");
    let ag_ws = AgentInstanceId::generate().expect("ws");
    let ag_thr = AgentInstanceId::generate().expect("thr");
    for (inst, scope) in [
        (&ag_owner, AgentPermissionScope::FullConversationShared),
        (&ag_ws, AgentPermissionScope::WorkspaceShared),
        (&ag_thr, AgentPermissionScope::ThreadShared),
    ] {
        store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("aid"),
                instance_id: inst.clone(),
                provider_id: ProviderId::parse("codex").expect("p"),
                display_name: "Agent".into(),
                terminal_id: "t".into(),
                capabilities: Vec::new(),
                permission_scope: scope,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms: 100,
            })
            .expect("reg");
    }
    store
        .update_agent_thread(&ag_owner, Some(&t1.id), 110)
        .expect("thr");
    let sid = SessionId::parse("ses_del_01").expect("s");
    let cid = ConversationId::parse("cv_del_01").expect("c");
    store
        .start_runtime_session(StartSessionInput {
            session_id: sid.clone(),
            instance_id: ag_owner.clone(),
            provider_session_id: None,
            terminal_id: "t".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 110,
        })
        .expect("start");
    store
        .verify_runtime_session(
            &sid,
            SessionVerificationEvidence {
                provider_id: ProviderId::parse("codex").expect("p"),
                provider_session_id: "nat-del".into(),
                source_method: CaptureMethod::SessionFile,
                verified_at: 110,
            },
        )
        .expect("ver");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: cid.clone(),
            session_id: sid,
            provider_conversation_id: None,
            thread_id: Some(t1.id.clone()),
            sharing_scope: ConversationSharingScope::ThreadShared,
            started_at: 110,
        })
        .expect("conv");
    let mid = MessageId::generate().expect("mid");
    store
        .capture_conversation_message(CaptureMessageInput {
            message_id: mid.clone(),
            conversation_id: cid.clone(),
            role: ConversationRole::Assistant,
            source_timestamp: Some(120),
            source_event_id: "del-ev-1".into(),
            body: "to be deleted".into(),
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::SessionFile,
            confidence: CaptureConfidence::Verified,
            captured_at: 120,
            agent_instance_id: Some(ag_owner),
        })
        .expect("cap");
    store
        .delete_conversation_message(&mid, None, 130)
        .expect("del msg");
    store
        .delete_conversation(&cid, None, 140)
        .expect("del conv");

    // WorkspaceShared reader in T1 sees both MessageDeleted & ConversationDeleted
    let t1_ws = store
        .get_workspace_delta_for_thread(&ag_ws, Some(&t1.id), 0, 50)
        .expect("t1");
    let t1_types: Vec<&str> = t1_ws.events.iter().map(|e| e.event_type.as_str()).collect();
    assert!(t1_types.contains(&"MessageDeleted"), "{t1_types:?}");
    assert!(t1_types.contains(&"ConversationDeleted"), "{t1_types:?}");

    // Wrong thread T2 MUST NOT see T1's deletion events
    let t2_ws = store
        .get_workspace_delta_for_thread(&ag_ws, Some(&t2.id), 0, 50)
        .expect("t2");
    assert!(
        t2_ws.events.is_empty(),
        "T1 events leaked into T2: {:?}",
        t2_ws.events
    );

    // Visibility boundary preserved: ThreadShared reader does NOT see WorkspaceShared deletion events
    let t1_thr = store
        .get_workspace_delta_for_thread(&ag_thr, Some(&t1.id), 0, 50)
        .expect("thr");
    let thr_types: Vec<&str> = t1_thr
        .events
        .iter()
        .map(|e| e.event_type.as_str())
        .collect();
    assert!(!thr_types.contains(&"MessageDeleted"));
    assert!(!thr_types.contains(&"ConversationDeleted"));
}
