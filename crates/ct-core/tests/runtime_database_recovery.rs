#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    Actor, ContextStore, EntryKind, OperationIdentity, PublishInput, ReadInput, SearchInput,
    StoreConfig, WorkspaceId,
};
use tempfile::tempdir;

#[test]
fn current_schema_reopens_without_migration_and_preserves_existing_entries() {
    let directory = tempdir().expect("temporary workspace directory");
    let path = directory.path().join("context.sqlite");
    let workspace_id = WorkspaceId::generate().expect("workspace id");
    let thread_id;
    {
        let mut store = ContextStore::open(&path, StoreConfig::for_app(workspace_id.clone()))
            .expect("create current schema");
        thread_id = store
            .create_thread("R12 schema preservation")
            .expect("thread")
            .id;
        store
            .publish(
                &Actor::human("spike-user"),
                &OperationIdentity::mint_manual().expect("operation identity"),
                PublishInput {
                    thread_id: thread_id.clone(),
                    kind: EntryKind::Requirement,
                    body: "Preserve this exact historical SQLite content.".into(),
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
                },
            )
            .expect("persist historical entry");
    }

    let mut store = ContextStore::open(&path, StoreConfig::for_adapter(workspace_id.clone()))
        .expect("open current schema without migration");
    assert_eq!(store.workspace_id(), &workspace_id);
    let result = store
        .search(
            &Actor::human("spike-user"),
            &thread_id,
            SearchInput {
                query: Some("historical SQLite content".into()),
                ..SearchInput::default()
            },
        )
        .expect("search persisted history");
    assert_eq!(result.items.len(), 1);
    let entry = store
        .read_actionable(
            &Actor::human("spike-user"),
            ReadInput {
                thread_id,
                entry_ref: result.items[0].entry_ref.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect("read preserved entry");
    assert_eq!(entry.body, "Preserve this exact historical SQLite content.");
}

#[test]
fn managed_pane_unregister_ends_its_runtime_session() {
    use ct_core::context::{AgentId, AgentInstanceId, ProviderId, SessionId};
    use ct_core::shared_runtime::{
        AgentPermissionScope, AgentRuntimeStatus, NativeIdentityStatus, RegisterAgentInstance,
        SharedStateRuntime, StartSessionInput,
    };

    let directory = tempdir().expect("temporary workspace directory");
    let workspace_id = WorkspaceId::generate().expect("workspace id");
    let db_path = directory.path().join("context.sqlite");
    let instance_id = AgentInstanceId::generate().expect("instance id");
    let session_id = SessionId::generate().expect("session id");
    {
        let mut store = ContextStore::open(&db_path, StoreConfig::for_app(workspace_id.clone()))
            .expect("open workspace store");
        store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("agent id"),
                instance_id: instance_id.clone(),
                provider_id: ProviderId::parse("codex").expect("provider"),
                display_name: "Codex 01".into(),
                terminal_id: "pane-01".into(),
                capabilities: Vec::new(),
                permission_scope: AgentPermissionScope::ThreadShared,
                runtime_status: AgentRuntimeStatus::Starting,
                now_ms: 200,
            })
            .expect("register agent");
        store
            .start_runtime_session(StartSessionInput {
                session_id: session_id.clone(),
                instance_id,
                provider_session_id: None,
                terminal_id: "pane-01".into(),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: 200,
            })
            .expect("start session");
    }
    let runtime =
        SharedStateRuntime::new(directory.path().join("bootstrap.sock")).expect("create runtime");
    runtime
        .register_managed_pane(
            "workspace:pane-01".into(),
            std::process::id(),
            Some(ct_core::context::ProviderId::parse("codex").expect("provider")),
            true,
            None,
        )
        .expect("register managed pane");
    runtime
        .track_managed_session(
            "workspace:pane-01".into(),
            workspace_id.clone(),
            db_path.clone(),
            session_id.clone(),
        )
        .expect("track session");
    runtime.unregister_managed_pane("workspace:pane-01");
    let store = ContextStore::open(&db_path, StoreConfig::for_adapter(workspace_id))
        .expect("reopen workspace store");
    assert!(
        store
            .get_runtime_session(&session_id)
            .expect("ended session")
            .ended_at
            .is_some_and(|ended_at| ended_at >= 200)
    );
}
