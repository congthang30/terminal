#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ContextClock, ContextErrorCode, ContextStore,
    ConversationKey, CreateGrantInput, DEFAULT_GRANT_TTL_MS, EntryDetails, EntryKind, EntrySource,
    FileChange, FileChangeAction, GrantScope, OperationIdentity, ProviderId, PublishInput,
    ReadInput, SearchInput, StoreConfig, TestSummary, VerificationStatus, WorkspaceId,
    sanitize_plain_text,
};

fn pub_in(thread_id: &ct_core::context::ThreadId, kind: EntryKind, body: &str) -> PublishInput {
    PublishInput {
        thread_id: thread_id.clone(),
        kind,
        body: body.to_string(),
        title: None,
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
    }
}

fn bind(
    store: &mut ContextStore,
    thread_id: &ct_core::context::ThreadId,
    principal: &str,
    provider: &str,
    scope: GrantScope,
) -> (Actor, ct_core::context::GrantBinding) {
    let inst = AgentInstanceId::generate().expect("inst");
    let conn = ConnectionId::generate().expect("conn");
    let conv = ConversationKey::generate().expect("conv");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: thread_id.clone(),
            principal: principal.to_string(),
            instance_id: inst,
            connection_id: conn.clone(),
            conversation_key: Some(conv.clone()),
            scope,
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");
    let actor = Actor::bound_agent(
        grant.id.clone(),
        principal,
        principal,
        Some(ProviderId::parse(provider).expect("p")),
        conn,
        Some(conv),
        EntrySource::Tool,
    );
    (actor, grant)
}

#[test]
fn cross_workspace_cross_thread_and_same_cwd_multi_instance_isolation() {
    let clock = ContextClock::fake(1_798_761_600_000);
    let mut cfg_w = StoreConfig::for_app(WorkspaceId::parse("ws_W").expect("w"));
    cfg_w.clock = clock.clone();
    let mut cfg_x = StoreConfig::for_app(WorkspaceId::parse("ws_X").expect("x"));
    cfg_x.clock = clock;

    let mut store_w = ContextStore::open_in_memory(cfg_w).expect("w");
    let mut store_x = ContextStore::open_in_memory(cfg_x).expect("x");

    let thr_w_hand = store_w.create_thread("Hand Tracking").expect("t1");
    let thr_w_docs = store_w.create_thread("Documentation").expect("t2");
    let thr_x_hand = store_x.create_thread("Hand Tracking").expect("tx");

    let (codex1, grant1) = bind(
        &mut store_w,
        &thr_w_hand.id,
        "codex-01",
        "codex",
        GrantScope::read_write_all(),
    );
    let (codex2, _grant2) = bind(
        &mut store_w,
        &thr_w_hand.id,
        "codex-02",
        "codex",
        GrantScope::read_write_all(),
    );

    // Codex 01 publishes an audience-restricted entry in Hand Tracking.
    let mut restricted = pub_in(&thr_w_hand.id, EntryKind::Analysis, "Canary only codex-01");
    restricted.audience_principals = Some(vec!["codex-01".to_string()]);
    let e_priv = store_w
        .publish(
            &codex1,
            &OperationIdentity::mint_local().expect("op"),
            restricted,
        )
        .expect("pub");

    // Codex 02 in same thread cannot search, read, OR supersede Codex 01's restricted entry.
    let s2 = store_w
        .search(&codex2, &thr_w_hand.id, SearchInput::default())
        .expect("s2");
    assert!(s2.items.is_empty());

    let r2 = store_w.read_actionable(
        &codex2,
        ReadInput {
            thread_id: thr_w_hand.id.clone(),
            entry_ref: e_priv.entry_ref.clone(),
            bytes: None,
            cursor: None,
        },
    );
    assert_eq!(r2.err().map(|e| e.code), Some(ContextErrorCode::NotFound));

    let mut bad_sup = pub_in(&thr_w_hand.id, EntryKind::Analysis, "Hijack attempt");
    bad_sup.supersedes = Some(e_priv.entry_ref);
    let sup_err = store_w.publish(
        &codex2,
        &OperationIdentity::mint_local().expect("op"),
        bad_sup,
    );
    assert_eq!(
        sup_err.err().map(|e| e.code),
        Some(ContextErrorCode::NotFound)
    );

    // Cross-thread access denied.
    let cross_thr = store_w.search(&codex1, &thr_w_docs.id, SearchInput::default());
    assert_eq!(
        cross_thr.err().map(|e| e.code),
        Some(ContextErrorCode::Denied)
    );

    // Cross-workspace grant fails unbound in workspace X.
    let cross_ws = store_x.search(&codex1, &thr_x_hand.id, SearchInput::default());
    assert_eq!(
        cross_ws.err().map(|e| e.code),
        Some(ContextErrorCode::Unbound)
    );

    // Wrong conversation key fails closed.
    let wrong_conv_actor = Actor::bound_agent(
        grant1.id,
        "codex-01",
        "codex-01",
        Some(ProviderId::parse("codex").expect("p")),
        grant1.connection_id,
        Some(ConversationKey::generate().expect("other conv")),
        EntrySource::Tool,
    );
    let conv_err = store_w.search(&wrong_conv_actor, &thr_w_hand.id, SearchInput::default());
    assert_eq!(
        conv_err.err().map(|e| e.code),
        Some(ContextErrorCode::Denied)
    );
}

fn expect_code<T>(res: Result<T, ct_core::context::ContextError>, expected: ContextErrorCode) {
    assert_eq!(res.err().map(|e| e.code), Some(expected));
}

#[test]
fn secrets_paths_escapes_verification_escalation_and_lifecycle_revocations() {
    let clock = ContextClock::fake(1_798_761_600_000);
    let mut cfg = StoreConfig::for_app(WorkspaceId::parse("ws_sec").expect("ws"));
    cfg.clock = clock.clone();
    let mut store = ContextStore::open_in_memory(cfg).expect("open");
    let thread = store.create_thread("Security").expect("thread");
    let (agent, _grant) = bind(
        &mut store,
        &thread.id,
        "agy-01",
        "agy",
        GrantScope::read_write_all(),
    );

    expect_code(
        store.publish(
            &agent,
            &OperationIdentity::mint_local().expect("op"),
            pub_in(
                &thread.id,
                EntryKind::Analysis,
                "leaked sk-ant-secret123456",
            ),
        ),
        ContextErrorCode::SecretBlocked,
    );

    let mut sec_meta = pub_in(&thread.id, EntryKind::Analysis, "normal body");
    sec_meta.title = Some("CT_SECRET_CANARY_999".to_string());
    expect_code(
        store.publish(
            &agent,
            &OperationIdentity::mint_local().expect("op"),
            sec_meta,
        ),
        ContextErrorCode::SecretBlocked,
    );

    let mut bad_path = pub_in(&thread.id, EntryKind::Implementation, "changes");
    bad_path.details = Some(EntryDetails {
        changes: Some(vec![FileChange {
            file: "../.env".to_string(),
            action: FileChangeAction::Modified,
        }]),
        tests: Some(TestSummary {
            passed: 1,
            failed: 0,
            command: None,
        }),
        known_issues: None,
        next_steps: None,
    });
    expect_code(
        store.publish(
            &agent,
            &OperationIdentity::mint_local().expect("op"),
            bad_path,
        ),
        ContextErrorCode::Invalid,
    );

    let mut self_verify = pub_in(&thread.id, EntryKind::Review, "looks good");
    self_verify.verification_status = Some(VerificationStatus::Human);
    expect_code(
        store.publish(
            &agent,
            &OperationIdentity::mint_local().expect("op"),
            self_verify,
        ),
        ContextErrorCode::Denied,
    );

    assert_eq!(
        sanitize_plain_text("hello \x1b[31mred\x1b[0m \x1b]0;title\x07\u{202E}ok"),
        "hello red ok"
    );

    store.archive_thread(&thread.id).expect("archive");
    expect_code(
        store.search(&agent, &thread.id, SearchInput::default()),
        ContextErrorCode::Denied,
    );
    store.restore_thread(&thread.id).expect("restore");
    expect_code(
        store.search(&agent, &thread.id, SearchInput::default()),
        ContextErrorCode::Denied,
    );

    let (agent2, _) = bind(
        &mut store,
        &thread.id,
        "codex-01",
        "codex",
        GrantScope::read_write_all(),
    );
    store.set_workspace_enabled(false).expect("disable");
    expect_code(
        store.search(&agent2, &thread.id, SearchInput::default()),
        ContextErrorCode::Denied,
    );
    store.set_workspace_enabled(true).expect("re-enable");
    expect_code(
        store.search(&agent2, &thread.id, SearchInput::default()),
        ContextErrorCode::Denied,
    );

    let (agent3, _) = bind(
        &mut store,
        &thread.id,
        "claude-01",
        "claude",
        GrantScope::read_only(),
    );
    clock.advance_ms(DEFAULT_GRANT_TTL_MS + 1);
    expect_code(
        store.search(&agent3, &thread.id, SearchInput::default()),
        ContextErrorCode::Denied,
    );
}
