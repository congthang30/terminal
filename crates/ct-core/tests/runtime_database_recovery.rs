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
fn v5_to_v6_migration_preserves_history_and_separates_same_provider_instances() {
    use ct_core::context::{AgentId, AgentInstanceId, ProviderId, SessionId};
    use ct_core::shared_runtime::{
        AgentCapability, AgentPermissionScope, AgentRuntimeStatus, NativeIdentityStatus,
        RegisterAgentInstance, StartSessionInput,
    };
    use rusqlite::Connection;

    let directory = tempdir().expect("temporary workspace directory");
    let path = directory.path().join("context.sqlite");
    let workspace_id = WorkspaceId::generate().expect("workspace id");
    let thread_id;
    {
        let mut store = ContextStore::open(&path, StoreConfig::for_app(workspace_id.clone()))
            .expect("create current schema");
        thread_id = store
            .create_thread("Migration preservation")
            .expect("thread")
            .id;
        store
            .publish(
                &Actor::human("spike-user"),
                &OperationIdentity::mint_manual().expect("operation identity"),
                PublishInput {
                    thread_id: thread_id.clone(),
                    kind: EntryKind::Requirement,
                    body: "Historical content survives the additive identity migration.".into(),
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
    let legacy = Connection::open(&path).expect("open synthetic v5 database");
    legacy
        .execute_batch(
            "DROP TABLE runtime_session; DROP TABLE agent_instance; DROP TABLE agent_registry;
             PRAGMA user_version=5;",
        )
        .expect("restore v5 schema shape");
    drop(legacy);

    let mut store = ContextStore::open(&path, StoreConfig::for_app(workspace_id.clone()))
        .expect("migrate v5 to v6");
    assert_eq!(store.workspace_state().expect("state").id, workspace_id);
    let first = RegisterAgentInstance {
        agent_id: AgentId::generate().expect("first agent id"),
        instance_id: AgentInstanceId::generate().expect("first instance id"),
        provider_id: ProviderId::parse("codex").expect("provider"),
        display_name: "Codex 01".into(),
        terminal_id: "pane-01".into(),
        capabilities: vec![AgentCapability::CaptureUserMessage],
        permission_scope: AgentPermissionScope::ThreadShared,
        runtime_status: AgentRuntimeStatus::Active,
        now_ms: 100,
    };
    let second = RegisterAgentInstance {
        agent_id: AgentId::generate().expect("second agent id"),
        instance_id: AgentInstanceId::generate().expect("second instance id"),
        provider_id: first.provider_id.clone(),
        display_name: "Codex 02".into(),
        terminal_id: "pane-02".into(),
        capabilities: vec![AgentCapability::NativeSessionIdentity],
        permission_scope: AgentPermissionScope::Private,
        runtime_status: AgentRuntimeStatus::Idle,
        now_ms: 101,
    };
    let first_record = store
        .register_agent_instance(first.clone())
        .expect("register first");
    let second_record = store
        .register_agent_instance(second.clone())
        .expect("register second");
    assert_ne!(first_record.instance_id, second_record.instance_id);
    assert_ne!(first_record.agent_id, second_record.agent_id);

    let native_session_id = "synthetic-codex-session-01".to_string();
    let session_id = SessionId::generate().expect("session id");
    let verified_attempt = StartSessionInput {
        session_id: session_id.clone(),
        instance_id: first.instance_id.clone(),
        provider_session_id: Some(native_session_id.clone()),
        terminal_id: first.terminal_id.clone(),
        parent_session_id: None,
        current_thread_id: Some(thread_id.clone()),
        identity_status: NativeIdentityStatus::Verified,
        started_at: 102,
    };
    assert!(store.start_runtime_session(verified_attempt).is_err());
    let session = store
        .start_runtime_session(StartSessionInput {
            session_id,
            instance_id: first.instance_id.clone(),
            provider_session_id: Some(native_session_id.clone()),
            terminal_id: first.terminal_id.clone(),
            parent_session_id: None,
            current_thread_id: Some(thread_id.clone()),
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 102,
        })
        .expect("start unverified session");
    let duplicate_provider_session = store.start_runtime_session(StartSessionInput {
        session_id: SessionId::generate().expect("duplicate test session id"),
        instance_id: second.instance_id.clone(),
        provider_session_id: Some(native_session_id),
        terminal_id: second.terminal_id.clone(),
        parent_session_id: None,
        current_thread_id: None,
        identity_status: NativeIdentityStatus::Unverified,
        started_at: 102,
    });
    assert!(duplicate_provider_session.is_err());
    let unknown = store
        .start_runtime_session(StartSessionInput {
            session_id: SessionId::generate().expect("session id"),
            instance_id: second.instance_id.clone(),
            provider_session_id: None,
            terminal_id: second.terminal_id.clone(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 103,
        })
        .expect("start unverified session");
    let first_record = store
        .get_agent_instance(&first.instance_id)
        .expect("updated first instance");
    assert_eq!(session.provider_id, first.provider_id);
    assert_eq!(session.identity_status, NativeIdentityStatus::Unverified);
    assert_eq!(unknown.identity_status, NativeIdentityStatus::Unverified);
    store
        .end_runtime_session(&session.session_id, 104)
        .expect("end session");

    let second_record = store
        .get_agent_instance(&second.instance_id)
        .expect("updated second instance");
    drop(store);
    let reopened =
        ContextStore::open(&path, StoreConfig::for_adapter(workspace_id)).expect("reopen v6");
    assert_eq!(
        reopened
            .get_agent_instance(&first.instance_id)
            .expect("first instance"),
        first_record
    );
    assert_eq!(
        reopened
            .get_agent_instance(&second.instance_id)
            .expect("second instance"),
        second_record
    );
    assert_eq!(
        reopened
            .get_runtime_session(&session.session_id)
            .expect("session")
            .ended_at,
        Some(104)
    );
    let result = reopened
        .search(
            &Actor::human("spike-user"),
            &thread_id,
            SearchInput {
                query: Some("additive identity migration".into()),
                ..SearchInput::default()
            },
        )
        .expect("search preserved history");
    assert_eq!(result.items.len(), 1);
    drop(reopened);
    let integrity = Connection::open(&path).expect("reopen migrated database");
    let integrity_result: String = integrity
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .expect("integrity check");
    assert_eq!(integrity_result, "ok");
    let foreign_key_errors: i64 = integrity
        .query_row("SELECT COUNT(*) FROM pragma_foreign_key_check", [], |row| {
            row.get(0)
        })
        .expect("foreign key check");
    assert_eq!(foreign_key_errors, 0);
}
