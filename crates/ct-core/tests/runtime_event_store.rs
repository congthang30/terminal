#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{ContextStore, StoreConfig, WorkspaceId};
use ct_core::shared_runtime::{AppendRuntimeEvent, EventVisibility};

#[test]
fn runtime_events_are_ordered_deduplicated_and_store_references_only() {
    let mut store = ContextStore::open_in_memory(StoreConfig::for_app(
        WorkspaceId::generate().expect("workspace id"),
    ))
    .expect("open runtime store");
    let first_input = AppendRuntimeEvent {
        aggregate_id: "msg_synthetic01".into(),
        aggregate_revision: 1,
        actor_id: Some("ag_synthetic01".into()),
        session_id: None,
        event_type: "AssistantMessageCompleted".into(),
        schema_version: 1,
        occurred_at: 300,
        correlation_id: Some("cv_synthetic01".into()),
        causation_id: None,
        idempotency_key: Some("provider:session:event-01".into()),
        payload_json: r#"{"message_id":"msg_synthetic01","revision":1}"#.into(),
        visibility: EventVisibility::FullConversationShared,
    };
    let first = store
        .append_runtime_event(first_input.clone())
        .expect("append first event");
    let replay = store
        .append_runtime_event(first_input.clone())
        .expect("replay idempotently");
    assert_eq!(first.event_id, replay.event_id);
    assert_eq!(first.sequence, 1);
    assert!(!first.payload_json.contains("conversation text"));

    let conflicting = AppendRuntimeEvent {
        payload_json: r#"{"message_id":"msg_synthetic01","revision":2}"#.into(),
        ..first_input
    };
    assert!(store.append_runtime_event(conflicting).is_err());

    let second = store
        .append_runtime_event(AppendRuntimeEvent {
            aggregate_id: "task_synthetic01".into(),
            aggregate_revision: 1,
            actor_id: None,
            session_id: None,
            event_type: "TaskCreated".into(),
            schema_version: 1,
            occurred_at: 301,
            correlation_id: None,
            causation_id: None,
            idempotency_key: None,
            payload_json: r#"{"task_id":"task_synthetic01"}"#.into(),
            visibility: EventVisibility::WorkspaceShared,
        })
        .expect("append second event");
    assert_eq!(second.sequence, 2);
}
