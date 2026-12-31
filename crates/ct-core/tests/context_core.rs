#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ContextClock, ContextErrorCode, ContextStore,
    ConversationKey, CreateGrantInput, DEFAULT_GRANT_TTL_MS, EntryDetails, EntryKind, EntrySource,
    FileChange, FileChangeAction, Freshness, GrantScope, Lifecycle, OperationIdentity,
    OperationKey, ProviderId, PublishInput, ReadInput, SearchInput, SearchResolution, StoreConfig,
    TestSummary, WorkspaceId,
};

fn mem_store(clock: ContextClock) -> ContextStore {
    let ws = WorkspaceId::parse("ws_mn_mocap").expect("ws id");
    let mut cfg = StoreConfig::for_app(ws);
    cfg.clock = clock;
    ContextStore::open_in_memory(cfg).expect("open mem store")
}

fn bind_rw(
    store: &mut ContextStore,
    thread_id: &ct_core::context::ThreadId,
    principal: &str,
    provider: &str,
) -> Actor {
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
            scope: GrantScope::read_write_all(),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");
    Actor::bound_agent(
        grant.id,
        principal,
        principal,
        Some(ProviderId::parse(provider).expect("prov")),
        conn,
        Some(conv),
        EntrySource::Tool,
    )
}

fn pub_input(thread_id: &ct_core::context::ThreadId, kind: EntryKind, body: &str) -> PublishInput {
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

#[test]
fn full_r_a_i_v_f_flow_and_stale_review_blocking() {
    let clock = ContextClock::fake(1_798_761_600_000);
    let mut store = mem_store(clock);
    let thread = store.create_thread("Hand Tracking").expect("thread");
    let human = Actor::human("User");
    let codex = bind_rw(&mut store, &thread.id, "codex-01", "codex");
    let agy = bind_rw(&mut store, &thread.id, "agy-01", "agy");
    let claude = bind_rw(&mut store, &thread.id, "claude-01", "claude");

    let r_rec = store
        .publish(
            &human,
            &OperationIdentity::mint_manual().expect("op"),
            pub_input(&thread.id, EntryKind::Requirement, "Fix 3D hand jitter"),
        )
        .expect("req");

    let mut a_in = pub_input(&thread.id, EntryKind::Analysis, "OneEuro filter missing");
    a_in.parents = vec![r_rec.entry_ref.clone()];
    a_in.title = Some("Jitter Analysis".to_string());
    let a_rec = store
        .publish(&codex, &OperationIdentity::mint_local().expect("op"), a_in)
        .expect("analysis");

    let s_a = store
        .search(
            &agy,
            &thread.id,
            SearchInput {
                kind: Some(EntryKind::Analysis),
                provider: Some(ProviderId::parse("codex").expect("p")),
                ..SearchInput::default()
            },
        )
        .expect("search");
    assert_eq!(s_a.resolution, SearchResolution::Unique);
    assert_eq!(s_a.items[0].entry_ref, a_rec.entry_ref);

    let mut i_in = pub_input(
        &thread.id,
        EntryKind::Implementation,
        "Added OneEuro filter",
    );
    i_in.parents = vec![a_rec.entry_ref.clone()];
    i_in.details = Some(EntryDetails {
        changes: Some(vec![FileChange {
            file: "src/hand.rs".to_string(),
            action: FileChangeAction::Modified,
        }]),
        tests: Some(TestSummary {
            passed: 12,
            failed: 0,
            command: Some("cargo test".to_string()),
        }),
        known_issues: None,
        next_steps: None,
    });
    let i_rec = store
        .publish(&agy, &OperationIdentity::mint_local().expect("op"), i_in)
        .expect("impl");

    let mut v_in = pub_input(&thread.id, EntryKind::Review, "Missing NaN clamp");
    v_in.parents = vec![i_rec.entry_ref.clone()];
    let v_rec = store
        .publish(&claude, &OperationIdentity::mint_local().expect("op"), v_in)
        .expect("review");

    // Supersede I v1 -> v2; review V pointing to I v1 becomes Stale.
    let mut i2_in = pub_input(&thread.id, EntryKind::Implementation, "Added NaN clamp");
    i2_in.supersedes = Some(i_rec.entry_ref.clone());
    let i2_rec = store
        .publish(&agy, &OperationIdentity::mint_local().expect("op"), i2_in)
        .expect("impl v2");
    assert_eq!(i2_rec.entry_ref.version, 2);
    assert_ne!(i2_rec.entry_ref.id, i_rec.entry_ref.id);

    let read_stale = store.read_actionable(
        &agy,
        ReadInput {
            thread_id: thread.id.clone(),
            entry_ref: v_rec.entry_ref.clone(),
            bytes: None,
            cursor: None,
        },
    );
    assert_eq!(
        read_stale.err().map(|e| e.code),
        Some(ContextErrorCode::StaleVersion)
    );

    let hist = store
        .read_historical(
            &human,
            ReadInput {
                thread_id: thread.id.clone(),
                entry_ref: v_rec.entry_ref.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect("historical read");
    assert_eq!(hist.meta.freshness, Freshness::Stale);

    let mut fix_stale = pub_input(&thread.id, EntryKind::Fix, "Fix based on stale review");
    fix_stale.parents = vec![v_rec.entry_ref];
    let err = store.publish(
        &agy,
        &OperationIdentity::mint_local().expect("op"),
        fix_stale,
    );
    assert_eq!(
        err.err().map(|e| e.code),
        Some(ContextErrorCode::StaleVersion)
    );
}

#[test]
fn idempotency_replay_conflict_duplicate_window_and_tombstone_delete() {
    let clock = ContextClock::fake(1_798_761_600_000);
    let mut store = mem_store(clock.clone());
    let thread = store.create_thread("Sync").expect("thread");
    let human = Actor::human("User");
    let codex = bind_rw(&mut store, &thread.id, "codex-01", "codex");

    let op_stable = OperationIdentity::provider_event(OperationKey::parse("ev_001").expect("k"));
    let r1 = store
        .publish(
            &codex,
            &op_stable,
            pub_input(&thread.id, EntryKind::Analysis, "Stable body"),
        )
        .expect("first publish");
    assert!(!r1.replayed);
    let rev_after_first = store.workspace_state().expect("ws").current_revision;

    let r_replay = store
        .publish(
            &codex,
            &op_stable,
            pub_input(&thread.id, EntryKind::Analysis, "Stable body"),
        )
        .expect("replay");
    assert!(r_replay.replayed);
    assert_eq!(r_replay.entry_ref, r1.entry_ref);
    assert_eq!(
        store.workspace_state().expect("ws").current_revision,
        rev_after_first
    );

    let conflict = store.publish(
        &codex,
        &op_stable,
        pub_input(&thread.id, EntryKind::Analysis, "Different body"),
    );
    assert_eq!(
        conflict.err().map(|e| e.code),
        Some(ContextErrorCode::Conflict)
    );

    let dup = store.publish(
        &codex,
        &OperationIdentity::mint_local().expect("op"),
        pub_input(&thread.id, EntryKind::Analysis, "Stable body"),
    );
    assert_eq!(
        dup.err().map(|e| e.code),
        Some(ContextErrorCode::PossibleDuplicate)
    );

    clock.advance_ms(6 * 60 * 1000);
    let after_window = store
        .publish(
            &codex,
            &OperationIdentity::mint_local().expect("op"),
            pub_input(&thread.id, EntryKind::Analysis, "Stable body"),
        )
        .expect("intentional repeat after 5m");
    assert_ne!(after_window.entry_ref.id, r1.entry_ref.id);

    // Supersede then delete head: v1 must NOT resurrect.
    let mut sup_in = pub_input(&thread.id, EntryKind::Analysis, "Updated v2");
    sup_in.supersedes = Some(r1.entry_ref.clone());
    let r2 = store
        .publish(
            &codex,
            &OperationIdentity::mint_local().expect("op"),
            sup_in,
        )
        .expect("v2");
    let del_rev = store
        .delete_entry(&human, &thread.id, &r2.entry_ref.id)
        .expect("delete v2");
    assert!(del_rev > r2.committed_revision);

    let hist = store
        .list_series_history(&human, &thread.id, &r1.entry_ref.id)
        .expect("history");
    assert_eq!(hist.len(), 2);
    assert_eq!(hist[0].lifecycle, Lifecycle::Superseded);
    assert_eq!(hist[1].lifecycle, Lifecycle::Deleted);

    // Delete v1 and verify replay returns GONE.
    store
        .delete_entry(&human, &thread.id, &r1.entry_ref.id)
        .expect("delete v1");
    let gone = store.publish(
        &codex,
        &op_stable,
        pub_input(&thread.id, EntryKind::Analysis, "Stable body"),
    );
    assert_eq!(gone.err().map(|e| e.code), Some(ContextErrorCode::Gone));
}
