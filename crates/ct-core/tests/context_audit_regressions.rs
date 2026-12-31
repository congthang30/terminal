#![allow(
    clippy::expect_used,
    reason = "audit regression tests assert security and correctness invariants"
)]

use ct_core::context::ingest::build_provider_event_key;
use ct_core::context::safety::{validate_body, validate_safe_rel_path};
use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ContextErrorCode, ContextStore, ContextWorker,
    CreateGrantInput, CreateTaskInput, DEFAULT_GRANT_TTL_MS, DEFAULT_TASK_OFFER_TTL_MS, EntryKind,
    EntryRef, EntrySource, GrantScope, OperationIdentity, PublishInput, ReadInput, SearchInput,
    StoreConfig, TaskPriority, ThreadId, WorkspaceId,
};
use tempfile::tempdir;

fn pub_doc(
    s: &mut ContextStore,
    tid: &ThreadId,
    actor: &Actor,
    body: &str,
    aud: Option<Vec<String>>,
) -> EntryRef {
    let op = OperationIdentity::mint_manual().expect("op");
    s.publish(
        actor,
        &op,
        PublishInput {
            thread_id: tid.clone(),
            kind: EntryKind::Analysis,
            body: body.into(),
            title: Some("Doc".into()),
            summary: None,
            tags: Vec::new(),
            task_id: None,
            parents: Vec::new(),
            supersedes: None,
            details: None,
            source_turn: None,
            audience_principals: aud,
            verification_status: None,
            allow_duplicate_intent: false,
        },
    )
    .expect("pub")
    .entry_ref
}

fn bind_scope(s: &mut ContextStore, tid: &ThreadId, p: &str, scope: GrantScope) -> Actor {
    let g = s
        .grant_access(CreateGrantInput {
            thread_id: tid.clone(),
            principal: p.into(),
            instance_id: AgentInstanceId::generate().expect("i"),
            connection_id: ConnectionId::generate().expect("c"),
            conversation_key: None,
            scope,
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");
    Actor::bound_agent(g.id, p, p, None, g.connection_id, None, EntrySource::Tool)
}

#[test]
fn p0_compact_cursors_under_256_bytes_and_single_doc_multipage_pagination() {
    let ws = WorkspaceId::generate().expect("ws");
    let mut s = ContextStore::open_in_memory(StoreConfig::for_app(ws)).expect("open");
    let tid = s.create_thread("Pagination").expect("t").id;
    let user = Actor::human("User");

    let mut refs = Vec::new();
    for i in 0..4 {
        let body = format!("Page content {i}: ").repeat(40);
        refs.push(pub_doc(&mut s, &tid, &user, &body, None));
    }

    let s1 = s
        .search(
            &user,
            &tid,
            SearchInput {
                limit: Some(1),
                ..Default::default()
            },
        )
        .expect("s1");
    let cur = s1.next.expect("search next cursor");
    assert!(cur.len() <= 256, "cursor len {} > 256", cur.len());
    let s2 = s
        .search(
            &user,
            &tid,
            SearchInput {
                limit: Some(1),
                cursor: Some(cur.clone()),
                ..Default::default()
            },
        )
        .expect("s2");
    assert_eq!(s2.items.len(), 1);
    let stale = s
        .search(
            &user,
            &tid,
            SearchInput {
                kind: Some(EntryKind::Analysis),
                limit: Some(1),
                cursor: Some(cur),
                ..Default::default()
            },
        )
        .expect_err("changed filter must invalidate search cursor");
    assert_eq!(stale.code, ContextErrorCode::StaleCursor);

    let target = refs[0].clone();
    let agent = bind_scope(
        &mut s,
        &tid,
        "manual-01",
        GrantScope::single_document(target.clone()),
    );
    let mut cursor = None;
    let mut pages = 0;
    loop {
        let out = s
            .read_actionable(
                &agent,
                ReadInput {
                    thread_id: tid.clone(),
                    entry_ref: target.clone(),
                    bytes: Some(256),
                    cursor,
                },
            )
            .expect("single doc page");
        pages += 1;
        assert_eq!(out.truncated, out.next.is_some());
        if let Some(ref c) = out.next {
            assert!(c.len() <= 256);
        }
        cursor = out.next;
        if cursor.is_none() {
            break;
        }
    }
    assert!(pages >= 2);
    let replay = s
        .read_actionable(
            &agent,
            ReadInput {
                thread_id: tid,
                entry_ref: target,
                bytes: Some(256),
                cursor: None,
            },
        )
        .expect_err("single doc grant must be consumed after final page");
    assert_eq!(replay.code, ContextErrorCode::Denied);
}

#[test]
fn p1_security_bypasses_secret_paths_serde_ids_and_acl_oracles_closed() {
    assert_eq!(
        validate_body("password=x\npassword=SuperSecretValue12345")
            .expect_err("s")
            .code,
        ContextErrorCode::SecretBlocked
    );
    assert_eq!(
        validate_body("token sk-\x1b[0mant-livekey1234567890")
            .expect_err("s")
            .code,
        ContextErrorCode::SecretBlocked
    );
    for bad in [
        ".env.local",
        "config\\.env.production",
        "id_rsa.bak",
        "C:\\Windows\\win.ini",
    ] {
        assert!(validate_safe_rel_path(bad).is_err(), "must reject {bad}");
    }
    assert!(serde_json::from_str::<WorkspaceId>("\"../../etc\"").is_err());

    let k0 = build_provider_event_key(
        "codex",
        "123e4567-e89b-12d3-a456-426614174000",
        "987fcdeb-51a2-43d7-9012-3456789abcde",
        0,
    )
    .expect("k0");
    let k1 = build_provider_event_key(
        "codex",
        "123e4567-e89b-12d3-a456-426614174000",
        "987fcdeb-51a2-43d7-9012-3456789abcde",
        1,
    )
    .expect("k1");
    assert_ne!(k0, k1);

    let ws = WorkspaceId::generate().expect("ws");
    let mut s = ContextStore::open_in_memory(StoreConfig::for_app(ws)).expect("open");
    let tid = s.create_thread("Sec").expect("t").id;
    let user = Actor::human("User");
    let priv_ref = pub_doc(
        &mut s,
        &tid,
        &user,
        "Restricted body",
        Some(vec!["user".into()]),
    );

    let list_only = GrantScope {
        can_read_list: true,
        can_read_metadata: false,
        can_read_body: false,
        allowed_write_kinds: Vec::new(),
        can_supersede_any: false,
        single_doc_ref: None,
        single_doc_consumed: false,
    };
    let probe = bind_scope(&mut s, &tid, "probe-01", list_only);
    let q_err = s
        .search(
            &probe,
            &tid,
            SearchInput {
                query: Some("Restricted".into()),
                ..Default::default()
            },
        )
        .expect_err("list-only must not query body");
    assert_eq!(q_err.code, ContextErrorCode::Denied);

    let other = bind_scope(&mut s, &tid, "other-01", GrantScope::read_only());
    let read_err = s
        .read_actionable(
            &other,
            ReadInput {
                thread_id: tid.clone(),
                entry_ref: EntryRef {
                    id: priv_ref.id,
                    version: 99,
                },
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("unauthorized version probe must return NOT_FOUND");
    assert_eq!(read_err.code, ContextErrorCode::NotFound);

    let task = s
        .create_task_draft(CreateTaskInput {
            thread_id: tid,
            parent_task_id: None,
            dedupe_key: None,
            source_principal: "user".into(),
            target_principal: "agy-01".into(),
            target_instance: None,
            description: "Task".into(),
            priority: TaskPriority::Normal,
            context_refs: Vec::new(),
            artifact_refs: Vec::new(),
            expected_output: None,
            acceptance_criteria: None,
            offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
        })
        .expect("task");
    let cancel_err = s
        .confirm_cancel_task(&other, &task.id, task.revision)
        .expect_err("third party cannot cancel task");
    assert_eq!(cancel_err.code, ContextErrorCode::Denied);
}

#[test]
fn p1_context_worker_shutdown_never_deadlocks_when_queue_full() {
    let dir = tempdir().expect("tempdir");
    let ws = WorkspaceId::generate().expect("ws");
    let mut worker =
        ContextWorker::spawn(dir.path().join("w.sqlite"), StoreConfig::for_app(ws)).expect("spawn");
    let mut submitted = 0usize;
    for _ in 0..70 {
        if worker
            .try_submit(16, |_store| {
                std::thread::sleep(std::time::Duration::from_millis(5));
                Ok(())
            })
            .is_ok()
        {
            submitted += 1;
        }
    }
    assert!(submitted > 0);
    worker.shutdown();
}
