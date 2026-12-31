#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::sync::{Arc, Barrier};
use std::thread;

use ct_core::context::{
    Actor, ContextClock, ContextErrorCode, ContextStore, CreateTaskInput,
    DEFAULT_TASK_OFFER_TTL_MS, EntryId, EntryRef, MAX_HANDOFF_DEPTH, StoreConfig, TaskPriority,
    TaskStatus, WorkspaceId,
};

fn base_task(thread_id: &ct_core::context::ThreadId, target: &str, desc: &str) -> CreateTaskInput {
    CreateTaskInput {
        thread_id: thread_id.clone(),
        parent_task_id: None,
        dedupe_key: None,
        source_principal: "codex-01".into(),
        target_principal: target.into(),
        target_instance: None,
        description: desc.into(),
        priority: TaskPriority::High,
        context_refs: vec![EntryRef {
            id: EntryId::parse("ent_analysis_01").expect("id"),
            version: 1,
        }],
        artifact_refs: Vec::new(),
        expected_output: Some("Fixed wrist jitter".into()),
        acceptance_criteria: Some("All unit tests pass".into()),
        offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
    }
}

#[test]
fn full_handoff_lifecycle_fencing_lease_expiry_and_human_verification() {
    let clock = ContextClock::fake(1_798_761_600_000);
    let mut cfg = StoreConfig::for_app(WorkspaceId::parse("ws_ho_01").expect("ws"));
    cfg.clock = clock.clone();
    let mut store = ContextStore::open_in_memory(cfg).expect("open");
    let thread = store.create_thread("Handoff").expect("thread");
    let human = Actor::human("User");
    let conn = ct_core::context::ConnectionId::generate().expect("c");
    let grant = store
        .grant_access(ct_core::context::CreateGrantInput {
            thread_id: thread.id.clone(),
            principal: "agy-01".into(),
            instance_id: ct_core::context::AgentInstanceId::generate().expect("i"),
            connection_id: conn.clone(),
            conversation_key: None,
            scope: ct_core::context::GrantScope::read_write_all(),
            ttl_ms: ct_core::context::DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");
    let agy = Actor::bound_agent(
        grant.id,
        "agy-01",
        "Agy 01",
        None,
        conn,
        None,
        ct_core::context::EntrySource::Tool,
    );

    let mut t_in = base_task(&thread.id, "agy-01", "Implement OneEuro filter");
    t_in.dedupe_key = Some("handoff_001".into());
    let draft = store.create_task_draft(t_in.clone()).expect("draft");
    assert_eq!(draft.status, TaskStatus::Draft);

    // Duplicate handoff with same dedupe_key returns original task without creating second one.
    let dup = store.create_task_draft(t_in).expect("idempotent dedupe");
    assert_eq!(dup.id, draft.id);

    let pending = store
        .dispatch_task(&human, &draft.id, draft.revision)
        .expect("dispatch");
    assert_eq!(pending.status, TaskStatus::Pending);

    let accepted = store
        .accept_task(&agy, &pending.id, pending.revision, Some(60_000))
        .expect("accept");
    assert_eq!(accepted.status, TaskStatus::Accepted);
    let token = accepted.active_fencing_token;
    assert_eq!(token, 1);

    let working = store
        .start_task_work(&agy, &accepted.id, token)
        .expect("working");
    assert_eq!(working.status, TaskStatus::Working);

    // Wrong fencing token rejected!
    let bad_tok = store.complete_task(&agy, &working.id, token + 99, "ent_impl_1");
    assert_eq!(
        bad_tok.err().map(|e| e.code),
        Some(ContextErrorCode::StaleVersion)
    );

    // Lease expiration blocks stale completion!
    clock.advance_ms(61_000);
    let expired = store.complete_task(&agy, &working.id, token, "ent_impl_1");
    assert_eq!(
        expired.err().map(|e| e.code),
        Some(ContextErrorCode::StaleVersion)
    );

    // Disconnect / pane closure blocks task cleanly (never auto-completed).
    let blocked = store
        .block_task("system", &working.id, "pane closed while working")
        .expect("block");
    assert_eq!(blocked.status, TaskStatus::Blocked);

    // Blocked task can be cleanly resumed with a new fencing token & lease!
    let resumed = store
        .resume_task(&agy, &blocked.id, blocked.revision, Some(60_000))
        .expect("resume");
    assert_eq!(resumed.status, TaskStatus::Working);
    assert!(resumed.active_fencing_token > blocked.active_fencing_token);

    // Publish real implementation entry and verify nonexistent result_entry_id is rejected.
    let op = ct_core::context::OperationIdentity::mint_manual().expect("op");
    let impl_rec = store
        .publish(
            &agy,
            &op,
            ct_core::context::PublishInput {
                thread_id: thread.id.clone(),
                kind: ct_core::context::EntryKind::Implementation,
                body: "Applied OneEuro filter fix.".into(),
                title: Some("Fix".into()),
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
        .expect("publish impl");
    assert_eq!(
        store
            .complete_task(
                &agy,
                &resumed.id,
                resumed.active_fencing_token,
                "ent_missing"
            )
            .err()
            .map(|e| e.code),
        Some(ContextErrorCode::NotFound)
    );
    let t2 = store
        .complete_task(
            &agy,
            &resumed.id,
            resumed.active_fencing_token,
            impl_rec.entry_ref.id.as_str(),
        )
        .expect("c2");
    assert_eq!(t2.status, TaskStatus::Completed);

    // Agent cannot self-verify.
    assert_eq!(
        store
            .verify_task(&agy, &t2.id, t2.revision, true, None)
            .err()
            .map(|e| e.code),
        Some(ContextErrorCode::Denied)
    );
    let verified = store
        .verify_task(&human, &t2.id, t2.revision, true, Some("Reviewed"))
        .expect("verify");
    assert_eq!(verified.status, TaskStatus::Verified);
    assert!(store.list_task_events(&t2.id).expect("events").len() >= 5);
}

#[test]
fn concurrent_dual_receiver_accept_has_one_winner_and_cycle_depth_limits_enforced() {
    let tmp = tempfile::tempdir().expect("tmp");
    let db_path = tmp.path().join("ws_ho").join("context.sqlite");
    let ws_id = WorkspaceId::parse("ws_ho_race").expect("ws");
    let mut store =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let thread = store.create_thread("Race").expect("thread");
    let human = Actor::human("User");

    let draft = store
        .create_task_draft(base_task(&thread.id, "agy-01", "Shared offer"))
        .expect("draft");
    let pending = store
        .dispatch_task(&human, &draft.id, draft.revision)
        .expect("dispatch");
    drop(store);

    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let b = Arc::clone(&barrier);
        let p = db_path.clone();
        let ws = ws_id.clone();
        let tid = pending.id.clone();
        let rev = pending.revision;
        handles.push(thread::spawn(move || {
            let mut s = ContextStore::open(&p, StoreConfig::for_adapter(ws)).expect("open");
            let actor = Actor::human("Receiver");
            b.wait();
            s.accept_task(&actor, &tid, rev, Some(60_000))
        }));
    }
    let mut wins = 0;
    let mut conflicts = 0;
    for h in handles {
        match h.join().expect("join") {
            Ok(_) => wins += 1,
            Err(e) => {
                assert_eq!(e.code, ContextErrorCode::Conflict);
                conflicts += 1;
            }
        }
    }
    assert_eq!(wins, 1);
    assert_eq!(conflicts, 1);

    // Cycle detection & max hop depth (5).
    let mut store = ContextStore::open(&db_path, StoreConfig::for_app(ws_id)).expect("reopen");
    let mut parent_id = pending.id;
    let mut cycle_in = base_task(&thread.id, "agy-01", "Loop back");
    cycle_in.parent_task_id = Some(parent_id.clone());
    assert_eq!(
        store.create_task_draft(cycle_in).err().map(|e| e.code),
        Some(ContextErrorCode::Conflict)
    );

    for hop in 1..=MAX_HANDOFF_DEPTH {
        let mut next = base_task(&thread.id, &format!("agent-{hop}"), &format!("Hop {hop}"));
        next.parent_task_id = Some(parent_id);
        parent_id = store.create_task_draft(next).expect("hop ok").id;
    }
    let mut too_deep = base_task(&thread.id, "agent-overflow", "Too deep");
    too_deep.parent_task_id = Some(parent_id);
    assert_eq!(
        store.create_task_draft(too_deep).err().map(|e| e.code),
        Some(ContextErrorCode::Conflict)
    );
}

#[test]
fn dispatch_task_verified_enforces_active_writable_target_grant() {
    use ct_core::context::{
        AgentInstanceId, ConnectionId, CreateGrantInput, DEFAULT_GRANT_TTL_MS, GrantScope,
    };
    let mut store = ContextStore::open_in_memory(StoreConfig::for_app(
        WorkspaceId::parse("ws_ho_v").expect("ws"),
    ))
    .expect("open");
    let thread = store.create_thread("Verify").expect("thread");
    let human = Actor::human("User");
    let draft = store
        .create_task_draft(base_task(&thread.id, "agy:ws:pane-1", "Fix review"))
        .expect("draft");
    let err = store.dispatch_task_verified(&human, &draft.id, draft.revision);
    assert_eq!(err.err().map(|e| e.code), Some(ContextErrorCode::Denied));

    let mk = |scope: GrantScope| CreateGrantInput {
        thread_id: thread.id.clone(),
        principal: "agy:ws:pane-1".into(),
        instance_id: AgentInstanceId::generate().expect("i"),
        connection_id: ConnectionId::generate().expect("c"),
        conversation_key: None,
        scope,
        ttl_ms: DEFAULT_GRANT_TTL_MS,
    };
    let ro = store.grant_access(mk(GrantScope::read_only())).expect("ro");
    let err = store.dispatch_task_verified(&human, &draft.id, draft.revision);
    assert_eq!(err.err().map(|e| e.code), Some(ContextErrorCode::Denied));
    store.revoke_grant(&ro.id).expect("revoke ro");

    store
        .grant_access(mk(GrantScope::read_write_all()))
        .expect("rw");
    let pending = store
        .dispatch_task_verified(&human, &draft.id, draft.revision)
        .expect("dispatch ok");
    assert_eq!(pending.status, TaskStatus::Pending);
}
