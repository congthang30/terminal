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
