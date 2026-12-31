#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    Actor, AgentInstanceId, AuthorizationMode, ConnectionId, ConnectionVerificationLevel,
    ContextErrorCode, ContextStore, ConversationKey, CreateGrantInput, DEFAULT_GRANT_TTL_MS,
    EntryKind, EntryRef, EntrySource, GrantScope, OperationIdentity, ProviderId, PublishInput,
    SharedStateRuntime, StoreConfig, WorkspaceId, resolve_grant_policy,
};

#[test]
fn p0_02_verification_level_permission_matrix_is_strictly_enforced() {
    let tmp = tempfile::tempdir().expect("tmp");
    let db = tmp.path().join("ws_auth").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_p0_02_matrix").expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("open");
    let thr = store.create_thread("Auth Matrix").expect("thr");
    let human = Actor::human("User");
    let doc = store
        .publish(
            &human,
            &OperationIdentity::mint_manual().expect("op"),
            PublishInput {
                thread_id: thr.id.clone(),
                kind: EntryKind::Requirement,
                body: "Baseline requirement".into(),
                title: Some("Req".into()),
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

    // 1. Unknown verification level is ALWAYS denied.
    assert_eq!(
        resolve_grant_policy(
            ConnectionVerificationLevel::Unknown,
            AuthorizationMode::ReadOnly
        )
        .expect_err("unknown must fail")
        .code,
        ContextErrorCode::Denied
    );
    let bad_unknown = store
        .grant_access(CreateGrantInput {
            thread_id: thr.id.clone(),
            principal: "unknown-agent".into(),
            instance_id: AgentInstanceId::generate().expect("i"),
            connection_id: ConnectionId::generate().expect("c"),
            conversation_key: None,
            scope: GrantScope::read_only_at(ConnectionVerificationLevel::Unknown),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect_err("unknown grant creation must fail");
    assert_eq!(bad_unknown.code, ContextErrorCode::Denied);

    // 2. ProcessVerified CANNOT receive write scope.
    assert_eq!(
        resolve_grant_policy(
            ConnectionVerificationLevel::ProcessVerified,
            AuthorizationMode::ExplicitUserThreadWrite,
        )
        .expect_err("process verified write must fail")
        .code,
        ContextErrorCode::Denied
    );
    let bad_proc_rw = store
        .grant_access(CreateGrantInput {
            thread_id: thr.id.clone(),
            principal: "proc-agent".into(),
            instance_id: AgentInstanceId::generate().expect("i"),
            connection_id: ConnectionId::generate().expect("c"),
            conversation_key: None,
            scope: GrantScope::read_write_at(ConnectionVerificationLevel::ProcessVerified),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect_err("process verified write creation must fail");
    assert_eq!(bad_proc_rw.code, ContextErrorCode::Denied);

    // 3. ConversationVerified REQUIRES conversation_key.
    let bad_conv = store
        .grant_access(CreateGrantInput {
            thread_id: thr.id.clone(),
            principal: "conv-missing".into(),
            instance_id: AgentInstanceId::generate().expect("i"),
            connection_id: ConnectionId::generate().expect("c"),
            conversation_key: None,
            scope: GrantScope::read_write_at(ConnectionVerificationLevel::ConversationVerified),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect_err("conversation verified without key must fail");
    assert_eq!(bad_conv.code, ContextErrorCode::Denied);

    // 4. SingleDocApproved enforces single_doc_ref and read-only.
    let (sd_scope, sd_conv, sd_ttl, sd_restricted) = resolve_grant_policy(
        ConnectionVerificationLevel::ConnectionVerified,
        AuthorizationMode::SingleDocument(doc.entry_ref.clone()),
    )
    .expect("single doc policy");
    assert!(sd_restricted);
    assert!(sd_conv.is_none());
    assert_eq!(sd_scope.single_doc_ref, Some(doc.entry_ref));
    assert!(sd_scope.allowed_write_kinds.is_empty());
    assert_eq!(sd_ttl, ct_core::context::SINGLE_DOC_TTL_MS);

    // 5. ExplicitUserThreadWrite allows Tool publish but DENIES Hook publish!
    let (rw_scope, rw_conv, rw_ttl, rw_restricted) = resolve_grant_policy(
        ConnectionVerificationLevel::PaneVerified,
        AuthorizationMode::ExplicitUserThreadWrite,
    )
    .expect("explicit rw");
    assert!(!rw_restricted);
    assert!(rw_conv.is_none());
    let conn_rw = ConnectionId::generate().expect("conn");
    let g_rw = store
        .grant_access(CreateGrantInput {
            thread_id: thr.id.clone(),
            principal: "codex:pane-1".into(),
            instance_id: AgentInstanceId::generate().expect("i"),
            connection_id: conn_rw.clone(),
            conversation_key: None,
            scope: rw_scope,
            ttl_ms: rw_ttl,
        })
        .expect("grant rw");
    let hook_actor = Actor::bound_agent(
        g_rw.id.clone(),
        "codex:pane-1",
        "Codex",
        Some(ProviderId::parse("codex").expect("p")),
        conn_rw,
        Some(ConversationKey::parse("conv_fake_123").expect("c")),
        EntrySource::Hook,
    );
    assert_eq!(
        store
            .verify_actor_thread_access(&hook_actor, &thr.id, true)
            .expect_err("hook must fail on non-conversation-verified grant")
            .code,
        ContextErrorCode::Denied
    );

    // 6. ConversationBound enforces exact conversation_key match for both Tool and Hook.
    let conv_ok = ConversationKey::parse("conv_exact_999").expect("conv");
    let conv_wrong = ConversationKey::parse("conv_other_888").expect("conv");
    let (cv_scope, cv_conv, cv_ttl, _) = resolve_grant_policy(
        ConnectionVerificationLevel::PaneVerified,
        AuthorizationMode::ConversationBound(conv_ok.clone()),
    )
    .expect("conv bound");
    let conn_cv = ConnectionId::generate().expect("conn");
    let g_cv = store
        .grant_access(CreateGrantInput {
            thread_id: thr.id.clone(),
            principal: "codex:conv-1".into(),
            instance_id: AgentInstanceId::generate().expect("i"),
            connection_id: conn_cv.clone(),
            conversation_key: cv_conv,
            scope: cv_scope,
            ttl_ms: cv_ttl,
        })
        .expect("grant cv");

    let right_hook = Actor::bound_agent(
        g_cv.id.clone(),
        "codex:conv-1",
        "Codex",
        Some(ProviderId::parse("codex").expect("p")),
        conn_cv.clone(),
        Some(conv_ok),
        EntrySource::Hook,
    );
    assert!(
        store
            .verify_actor_thread_access(&right_hook, &thr.id, true)
            .is_ok()
    );
    let wrong_hook = Actor::bound_agent(
        g_cv.id,
        "codex:conv-1",
        "Codex",
        Some(ProviderId::parse("codex").expect("p")),
        conn_cv,
        Some(conv_wrong),
        EntrySource::Hook,
    );
    assert_eq!(
        store
            .verify_actor_thread_access(&wrong_hook, &thr.id, true)
            .expect_err("mismatched conv must fail")
            .code,
        ContextErrorCode::Denied
    );
    let _ = EntryRef {
        id: ct_core::context::EntryId::generate().expect("id"),
        version: 1,
    };
}

#[test]
fn p0_02_double_confirm_manual_pair_fails_closed_without_orphan_grant() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_dbl").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_p0_02_dbl").expect("ws");
    let host = SharedStateRuntime::new(sock).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");
    let tid = host
        .run_on_workspace(&ws, &db, 256, |s| s.create_thread("Pair Thread"))
        .expect("thr")
        .id;

    host.open_pairing_window().expect("open");
    let fp = host
        .registry()
        .lock()
        .expect("lock")
        .register_manual_pair(
            ConnectionId::generate().expect("c"),
            ct_core::pty::platform_ipc::current_uid(),
            std::process::id(),
            Some("codex".into()),
        )
        .expect("reg pair");

    let first = host
        .approve_pending_pair(&ws, &db, &tid, &fp.pair_id, None, "Codex 01".into())
        .expect("first confirm");
    assert_eq!(first.status, ct_core::context::ConnectionStatus::Restricted);

    // Second approve on same pair_id MUST fail and leave only 1 active grant in SQLite!
    assert!(
        host.approve_pending_pair(&ws, &db, &tid, &fp.pair_id, None, "Codex 01".into())
            .is_err()
    );
    let grants = host
        .run_on_workspace(&ws, &db, 256, |s| s.list_active_grants())
        .expect("grants");
    assert_eq!(grants.len(), 1);
    assert!(
        grants[0].scope.allowed_write_kinds.is_empty(),
        "default manual pair must be read-only"
    );
    host.shutdown();
}
