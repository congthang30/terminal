#![allow(
    clippy::expect_used,
    reason = "integration tests assert deterministic search and summary invariants"
)]

use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ContextLevel, ContextStore, CreateGrantInput,
    CreateTaskInput, DEFAULT_GRANT_TTL_MS, DEFAULT_TASK_OFFER_TTL_MS, EntryDetails, EntryKind,
    EntrySource, FileChange, FileChangeAction, GrantScope, OperationIdentity, ProviderId,
    PublishInput, SearchInput, StoreConfig, TaskPriority, TestSummary, WorkspaceId,
    truncate_to_budget_utf8,
};
use tempfile::tempdir;
use unicode_normalization::UnicodeNormalization;

#[test]
fn vietnamese_nfc_nfd_stroked_d_and_identifier_fts5_search() {
    let dir = tempdir().expect("tempdir");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store =
        ContextStore::open(&dir.path().join("fts.sqlite"), StoreConfig::for_app(ws)).expect("open");
    let tid = store.create_thread("Đăng nhập & Bàn tay").expect("t").id;
    let user = Actor::human("User");

    let nfd_title: String = "Đăng nhập xác thực Đặng đỗ".nfd().collect();
    let op1 = OperationIdentity::mint_manual().expect("op1");
    let r1 = store
        .publish(
            &user,
            &op1,
            PublishInput {
                thread_id: tid.clone(),
                kind: EntryKind::Analysis,
                body: "Sửa lỗi hand_tracking_v2 tại src/auth/login.rs cho người dùng.".into(),
                title: Some(nfd_title),
                summary: Some("Phân tích đăng nhập".into()),
                tags: vec!["xác-thực".into()],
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
        .expect("pub1");

    for q in [
        "dang nhap",
        "Đăng nhập",
        "dang do",
        "hand_tracking_v2",
        "login.rs",
    ] {
        let out = store
            .search(
                &user,
                &tid,
                SearchInput {
                    query: Some(q.into()),
                    ..Default::default()
                },
            )
            .expect("search");
        assert_eq!(out.items.len(), 1, "expected FTS5 match for query '{q}'");
        assert_eq!(out.items[0].entry_ref, r1.entry_ref);
    }

    assert_eq!(
        store.fts_row_count(r1.entry_ref.id.as_str()).expect("cnt"),
        1
    );

    // Tombstone delete immediately removes from FTS5 index
    store
        .delete_entry(&user, &tid, &r1.entry_ref.id)
        .expect("delete");
    assert_eq!(
        store.fts_row_count(r1.entry_ref.id.as_str()).expect("cnt"),
        0
    );
    let after_del = store
        .search(
            &user,
            &tid,
            SearchInput {
                query: Some("dang nhap".into()),
                ..Default::default()
            },
        )
        .expect("search after del");
    assert!(after_del.items.is_empty());

    // Rebuild index keeps deleted entries absent
    let indexed = store.rebuild_search_index().expect("rebuild");
    assert_eq!(indexed, 0);
}

#[test]
fn template_summary_invalidation_acl_and_utf8_budgets() {
    let dir = tempdir().expect("tempdir");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store =
        ContextStore::open(&dir.path().join("sum.sqlite"), StoreConfig::for_app(ws)).expect("open");
    let tid = store.create_thread("Hand Tracking Auth").expect("t").id;
    let user = Actor::human("User");

    let op_req = OperationIdentity::mint_manual().expect("op");
    let req = store
        .publish(
            &user,
            &op_req,
            PublishInput {
                thread_id: tid.clone(),
                kind: EntryKind::Requirement,
                body: "Stabilize 3D hand tracking without jitter".into(),
                title: Some("Fix hand jitter".into()),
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
        .expect("req");

    let op_dec = OperationIdentity::mint_manual().expect("op");
    let _dec = store
        .publish(
            &user,
            &op_dec,
            PublishInput {
                thread_id: tid.clone(),
                kind: EntryKind::Decision,
                body: "Use One-Euro filter for wrist smoothing".into(),
                title: Some("Architecture: One-Euro filter".into()),
                summary: None,
                tags: Vec::new(),
                task_id: None,
                parents: Vec::new(),
                supersedes: None,
                details: None,
                source_turn: None,
                audience_principals: Some(vec!["user".into()]),
                verification_status: None,
                allow_duplicate_intent: false,
            },
        )
        .expect("dec");

    let op_impl = OperationIdentity::mint_manual().expect("op");
    let impl_r = store
        .publish(
            &user,
            &op_impl,
            PublishInput {
                thread_id: tid.clone(),
                kind: EntryKind::Implementation,
                body: "Implemented One-Euro smoothing in filter.rs".into(),
                title: Some("Agy implemented filter".into()),
                summary: None,
                tags: Vec::new(),
                task_id: None,
                parents: vec![req.entry_ref.clone()],
                supersedes: None,
                details: Some(EntryDetails {
                    changes: Some(vec![FileChange {
                        file: "src/hand/filter.rs".into(),
                        action: FileChangeAction::Modified,
                    }]),
                    tests: Some(TestSummary {
                        command: Some("cargo test".into()),
                        passed: 12,
                        failed: 0,
                    }),
                    ..Default::default()
                }),
                source_turn: None,
                audience_principals: None,
                verification_status: None,
                allow_duplicate_intent: false,
            },
        )
        .expect("impl");

    // Create a pending and a blocked handoff task
    let task = store
        .create_task_draft(CreateTaskInput {
            thread_id: tid.clone(),
            parent_task_id: None,
            dedupe_key: Some("k1".into()),
            source_principal: "codex-01".into(),
            target_principal: "agy-01".into(),
            target_instance: None,
            description: "Handle authentication token refresh".into(),
            priority: TaskPriority::High,
            context_refs: vec![impl_r.entry_ref.clone()],
            artifact_refs: Vec::new(),
            expected_output: None,
            acceptance_criteria: None,
            offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
        })
        .expect("task");
    store
        .dispatch_task(&user, &task.id, task.revision)
        .expect("dispatch");

    let summary = store.generate_thread_summary(&user, &tid).expect("summary");
    assert_eq!(summary.approved_requirements.len(), 1);
    assert_eq!(summary.decisions.len(), 1);
    assert_eq!(summary.completed_work.len(), 1);
    assert_eq!(summary.reported_files, vec!["src/hand/filter.rs"]);
    assert_eq!(summary.test_results.len(), 1);
    assert_eq!(summary.next_steps.len(), 1);
    assert!(summary.source_refs.contains(&req.entry_ref));

    // Restricted agent does NOT see the user-only decision in its summary
    let inst = AgentInstanceId::generate().expect("inst");
    let conn = ConnectionId::generate().expect("conn");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: tid.clone(),
            principal: "claude-01".into(),
            instance_id: inst,
            connection_id: conn.clone(),
            conversation_key: None,
            scope: GrantScope::read_write_all(),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");
    let claude = Actor::bound_agent(
        grant.id,
        "claude-01",
        "Claude 01",
        Some(ProviderId::parse("claude").expect("prov")),
        conn,
        None,
        EntrySource::Tool,
    );
    let agent_sum = store
        .generate_thread_summary(&claude, &tid)
        .expect("agent summary");
    assert!(agent_sum.decisions.is_empty());
    assert_eq!(agent_sum.approved_requirements.len(), 1);

    // Deleting requirement invalidates cached summary immediately
    store
        .delete_entry(&user, &tid, &req.entry_ref.id)
        .expect("del req");
    let sum_after = store
        .generate_thread_summary(&user, &tid)
        .expect("summary after delete");
    assert!(sum_after.approved_requirements.is_empty());
    let (rendered, _) = sum_after.render_plain_text(ContextLevel::L1ThreadSummary.max_utf8_bytes());
    assert!(!rendered.contains("Fix hand jitter"));

    // UTF-8 multi-byte budget truncation never panics or splits char boundaries
    let vn = "Tiếng Việt có dấu rất dài ".repeat(30);
    let (cut, truncated) = truncate_to_budget_utf8(&vn, 37);
    assert!(truncated);
    assert!(cut.len() <= 37);
    assert!(std::str::from_utf8(cut.as_bytes()).is_ok());
}
