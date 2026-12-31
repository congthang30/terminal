#![allow(
    clippy::expect_used,
    reason = "E2E scenario tests assert acceptance criteria invariants"
)]

use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ContextClock, ContextErrorCode, ContextStore,
    CreateGrantInput, CreateTaskInput, DEFAULT_GRANT_TTL_MS, DEFAULT_TASK_OFFER_TTL_MS,
    EntryDetails, EntryKind, EntryRef, EntrySource, FileChange, FileChangeAction, GrantScope,
    OperationIdentity, ProviderId, PublishInput, SearchInput, SearchResolution, StoreConfig,
    TaskPriority, ThreadId, WorkspaceId,
};
use tempfile::tempdir;

fn pub_item(
    s: &mut ContextStore,
    tid: &ThreadId,
    actor: &Actor,
    kind: EntryKind,
    title: &str,
    files: &[&str],
    parents: Vec<EntryRef>,
) -> EntryRef {
    let op = OperationIdentity::mint_manual().expect("op");
    let details = (!files.is_empty()).then(|| EntryDetails {
        changes: Some(
            files
                .iter()
                .map(|f| FileChange {
                    file: (*f).to_string(),
                    action: FileChangeAction::Modified,
                })
                .collect(),
        ),
        ..Default::default()
    });
    s.publish(
        actor,
        &op,
        PublishInput {
            thread_id: tid.clone(),
            kind,
            body: format!("Body for {title}"),
            title: Some(title.into()),
            summary: None,
            tags: Vec::new(),
            task_id: None,
            parents,
            supersedes: None,
            details,
            source_turn: None,
            audience_principals: None,
            verification_status: None,
            allow_duplicate_intent: false,
        },
    )
    .expect("pub")
    .entry_ref
}

fn bind_agent(s: &mut ContextStore, tid: &ThreadId, p: &str, prov: &str) -> Actor {
    let g = s
        .grant_access(CreateGrantInput {
            thread_id: tid.clone(),
            principal: p.into(),
            instance_id: AgentInstanceId::generate().expect("i"),
            connection_id: ConnectionId::generate().expect("c"),
            conversation_key: None,
            scope: GrantScope::read_write_all(),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("g");
    Actor::bound_agent(
        g.id,
        p,
        p,
        Some(ProviderId::parse(prov).expect("prov")),
        g.connection_id,
        None,
        EntrySource::Tool,
    )
}

#[test]
fn scenario_d_persistence_survives_restart_without_reviving_revoked_grants() {
    let dir = tempdir().expect("tempdir");
    let db = dir.path().join("scenario_d.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let user = Actor::human("User");

    let (tid, eref, revoked_actor) = {
        let mut s = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("open");
        let tid = s.create_thread("Hand Tracking").expect("t").id;
        let r = pub_item(
            &mut s,
            &tid,
            &user,
            EntryKind::Requirement,
            "60fps",
            &[],
            vec![],
        );
        let actor = bind_agent(&mut s, &tid, "codex-01", "codex");
        if let ct_core::context::ActorKind::BoundAgent { ref grant_id, .. } = actor.kind {
            s.revoke_grant(grant_id).expect("revoke");
        }
        (tid, r, actor)
    };

    let reopened = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("reopen");
    assert_eq!(reopened.list_threads(false).expect("list")[0].id, tid);
    let found = reopened
        .search(&user, &tid, SearchInput::default())
        .expect("s");
    assert_eq!(found.items[0].entry_ref, eref);

    let err = reopened
        .search(&revoked_actor, &tid, SearchInput::default())
        .expect_err("revoked grant must remain denied after restart");
    assert_eq!(err.code, ContextErrorCode::Denied);
}

#[test]
fn scenario_e_multiple_features_and_ambiguity_resolution() {
    let ws = WorkspaceId::generate().expect("ws");
    let mut cfg = StoreConfig::for_app(ws);
    cfg.clock = ContextClock::fake(1_000_000);
    let mut s = ContextStore::open_in_memory(cfg).expect("open");
    let t1 = s.create_thread("Hand Tracking").expect("t1").id;
    let t2 = s.create_thread("Authentication").expect("t2").id;
    let u = Actor::human("User");

    for title in ["Jitter analysis #1", "Jitter analysis #2"] {
        pub_item(&mut s, &t1, &u, EntryKind::Analysis, title, &[], vec![]);
    }
    assert_eq!(
        s.search(&u, &t2, SearchInput::default())
            .expect("t2")
            .resolution,
        SearchResolution::Empty
    );
    let amb = s
        .search(
            &u,
            &t1,
            SearchInput {
                kind: Some(EntryKind::Analysis),
                ..Default::default()
            },
        )
        .expect("amb");
    assert_eq!(amb.resolution, SearchResolution::Ambiguous);
    assert_eq!(amb.items.len(), 2);

    let uniq = s
        .search(
            &u,
            &t1,
            SearchInput {
                kind: Some(EntryKind::Analysis),
                query: Some("#2".into()),
                ..Default::default()
            },
        )
        .expect("uniq");
    assert_eq!(uniq.resolution, SearchResolution::Unique);
}

#[test]
fn scenario_f_cross_agent_knowledge_answers_all_seven_questions() {
    let ws = WorkspaceId::generate().expect("ws");
    let mut s = ContextStore::open_in_memory(StoreConfig::for_app(ws)).expect("open");
    let tid = s.create_thread("Hand Tracking + Auth").expect("t").id;
    let u = Actor::human("User");
    let codex = bind_agent(&mut s, &tid, "codex-01", "codex");
    let agy = bind_agent(&mut s, &tid, "agy-01", "agy");
    let claude = bind_agent(&mut s, &tid, "claude-01", "claude");

    let dec = pub_item(
        &mut s,
        &tid,
        &u,
        EntryKind::Decision,
        "SQLite WAL",
        &[],
        vec![],
    );
    let ana = pub_item(
        &mut s,
        &tid,
        &codex,
        EntryKind::Analysis,
        "Quat jitter",
        &[],
        vec![dec],
    );
    let imp = pub_item(
        &mut s,
        &tid,
        &agy,
        EntryKind::Implementation,
        "Slerp smoothing",
        &["src/hand/quat.rs", "src/hand/filter.rs"],
        vec![ana],
    );
    let rev = pub_item(
        &mut s,
        &tid,
        &claude,
        EntryKind::Review,
        "Zero-norm guard",
        &[],
        vec![imp],
    );
    let _fix = pub_item(
        &mut s,
        &tid,
        &agy,
        EntryKind::Fix,
        "Fixed zero-norm",
        &["src/hand/quat.rs"],
        vec![rev.clone()],
    );

    let task = s
        .create_task_draft(CreateTaskInput {
            thread_id: tid.clone(),
            parent_task_id: None,
            dedupe_key: Some("auth-1".into()),
            source_principal: "user".into(),
            target_principal: "codex-02".into(),
            target_instance: None,
            description: "Handle authentication OAuth refresh".into(),
            priority: TaskPriority::High,
            context_refs: Vec::new(),
            artifact_refs: Vec::new(),
            expected_output: None,
            acceptance_criteria: None,
            offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
        })
        .expect("task");
    s.dispatch_task(&u, &task.id, task.revision)
        .expect("dispatch");

    let q_codex = s
        .search(
            &u,
            &tid,
            SearchInput {
                provider: Some(ProviderId::parse("codex").expect("p")),
                ..Default::default()
            },
        )
        .expect("q1");
    assert_eq!(q_codex.items.len(), 1);
    let sum = s.generate_thread_summary(&u, &tid).expect("summary");
    assert!(sum.reported_files.contains(&"src/hand/quat.rs".to_string()));
    assert!(
        sum.open_issues
            .iter()
            .any(|i| i.title.contains("Zero-norm"))
    );
    assert!(sum.decisions.iter().any(|d| d.title.contains("SQLite")));
    assert!(sum.next_steps.iter().any(|n| n.contains("codex-02")));
    let fixes = s
        .search(
            &u,
            &tid,
            SearchInput {
                kind: Some(EntryKind::Fix),
                related_to: Some(rev),
                ..Default::default()
            },
        )
        .expect("q7");
    assert_eq!(fixes.items.len(), 1);
}
