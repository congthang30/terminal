use rusqlite::OptionalExtension;

use crate::context::error::map_sqlite_error;
use crate::context::safety::check_no_secrets;
use crate::context::{ContextError, ContextStore, EventId};
use crate::shared_runtime::events::{AppendRuntimeEvent, RuntimeEventRecord};

impl ContextStore {
    pub fn append_runtime_event(
        &mut self,
        event: AppendRuntimeEvent,
    ) -> Result<RuntimeEventRecord, ContextError> {
        validate_event(&event)?;
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let record = append_runtime_event_tx(&tx, &workspace_id, event)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(record)
    }
}

pub(crate) fn append_runtime_event_tx(
    tx: &rusqlite::Transaction<'_>,
    workspace_id: &crate::context::WorkspaceId,
    event: AppendRuntimeEvent,
) -> Result<RuntimeEventRecord, ContextError> {
    validate_event(&event)?;
    if let Some(key) = &event.idempotency_key
        && let Some(record) = load_by_idempotency(tx, workspace_id, key)?
    {
        return if same_event(&record, &event) {
            Ok(record)
        } else {
            Err(ContextError::conflict(
                "event idempotency key has different content",
            ))
        };
    }
    let sequence = next_sequence(tx, workspace_id.as_str())?;
    let event_id = EventId::generate()?;
    insert_event(tx, workspace_id.as_str(), sequence, &event_id, &event)?;
    Ok(RuntimeEventRecord {
        event_id,
        workspace_id: workspace_id.clone(),
        sequence,
        aggregate_id: event.aggregate_id,
        aggregate_revision: event.aggregate_revision,
        actor_id: event.actor_id,
        session_id: event.session_id,
        event_type: event.event_type,
        schema_version: event.schema_version,
        occurred_at: event.occurred_at,
        correlation_id: event.correlation_id,
        causation_id: event.causation_id,
        idempotency_key: event.idempotency_key,
        payload_json: event.payload_json,
        visibility: event.visibility,
    })
}

fn validate_event(event: &AppendRuntimeEvent) -> Result<(), ContextError> {
    if event.aggregate_id.is_empty()
        || event.aggregate_id.len() > 160
        || event.aggregate_revision <= 0
        || event.event_type.is_empty()
        || event.event_type.len() > 96
        || event.schema_version <= 0
        || event.occurred_at < 0
        || event.payload_json.len() > 16 * 1024
    {
        return Err(ContextError::invalid("runtime event fields are invalid"));
    }
    if serde_json::from_str::<serde_json::Value>(&event.payload_json).is_err() {
        return Err(ContextError::invalid(
            "runtime event payload must be valid JSON",
        ));
    }
    check_no_secrets(&event.payload_json)?;
    for value in [
        &event.actor_id,
        &event.correlation_id,
        &event.causation_id,
        &event.idempotency_key,
    ]
    .into_iter()
    .flatten()
    {
        if value.is_empty() || value.len() > 512 || value.chars().any(char::is_control) {
            return Err(ContextError::invalid(
                "runtime event reference field is invalid",
            ));
        }
    }
    Ok(())
}

fn next_sequence(tx: &rusqlite::Transaction<'_>, workspace_id: &str) -> Result<i64, ContextError> {
    tx.query_row(
        "SELECT COALESCE(MAX(sequence_no),0)+1 FROM runtime_event WHERE workspace_id=?1",
        [workspace_id],
        |row| row.get(0),
    )
    .map_err(map_sqlite_error)
}

fn insert_event(
    tx: &rusqlite::Transaction<'_>,
    workspace_id: &str,
    sequence: i64,
    event_id: &EventId,
    event: &AppendRuntimeEvent,
) -> Result<(), ContextError> {
    tx.execute(
        "INSERT INTO runtime_event(event_id,workspace_id,sequence_no,aggregate_id,aggregate_revision,
         actor_id,session_id,event_type,schema_version,occurred_ms,correlation_id,causation_id,
         idempotency_key,payload_json,visibility) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)",
        rusqlite::params![event_id.as_str(), workspace_id, sequence, event.aggregate_id, event.aggregate_revision,
            event.actor_id, event.session_id.as_ref().map(crate::context::SessionId::as_str), event.event_type,
            event.schema_version, event.occurred_at, event.correlation_id, event.causation_id,
            event.idempotency_key, event.payload_json, event.visibility.as_str()],
    ).map_err(map_sqlite_error)?;
    Ok(())
}

fn load_by_idempotency(
    tx: &rusqlite::Transaction<'_>,
    workspace_id: &crate::context::WorkspaceId,
    key: &str,
) -> Result<Option<RuntimeEventRecord>, ContextError> {
    tx.query_row(
        "SELECT event_id,sequence_no,aggregate_id,aggregate_revision,actor_id,session_id,event_type,
         schema_version,occurred_ms,correlation_id,causation_id,idempotency_key,payload_json,visibility
         FROM runtime_event WHERE workspace_id=?1 AND idempotency_key=?2",
        rusqlite::params![workspace_id.as_str(), key],
        |row| Ok((row.get::<_, String>(0)?,row.get::<_, i64>(1)?,row.get::<_, String>(2)?,row.get::<_, i64>(3)?,
            row.get::<_, Option<String>>(4)?,row.get::<_, Option<String>>(5)?,row.get::<_, String>(6)?,row.get::<_, i64>(7)?,
            row.get::<_, i64>(8)?,row.get::<_, Option<String>>(9)?,row.get::<_, Option<String>>(10)?,row.get::<_, Option<String>>(11)?,
            row.get::<_, String>(12)?,row.get::<_, String>(13)?)),
    ).optional().map_err(map_sqlite_error)?.map(|row| decode_event(row, workspace_id.clone())).transpose()
}

type EventRow = (
    String,
    i64,
    String,
    i64,
    Option<String>,
    Option<String>,
    String,
    i64,
    i64,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    String,
);

fn decode_event(
    row: EventRow,
    workspace_id: crate::context::WorkspaceId,
) -> Result<RuntimeEventRecord, ContextError> {
    let visibility = match row.13.as_str() {
        "private" => crate::shared_runtime::events::EventVisibility::Private,
        "task_shared" => crate::shared_runtime::events::EventVisibility::TaskShared,
        "thread_shared" => crate::shared_runtime::events::EventVisibility::ThreadShared,
        "workspace_shared" => crate::shared_runtime::events::EventVisibility::WorkspaceShared,
        "full_conversation_shared" => {
            crate::shared_runtime::events::EventVisibility::FullConversationShared
        }
        _ => {
            return Err(ContextError::incompatible(
                "stored event visibility invalid",
            ));
        }
    };
    Ok(RuntimeEventRecord {
        event_id: EventId::parse(row.0)?,
        workspace_id,
        sequence: row.1,
        aggregate_id: row.2,
        aggregate_revision: row.3,
        actor_id: row.4,
        session_id: row.5.map(crate::context::SessionId::parse).transpose()?,
        event_type: row.6,
        schema_version: row.7,
        occurred_at: row.8,
        correlation_id: row.9,
        causation_id: row.10,
        idempotency_key: row.11,
        payload_json: row.12,
        visibility,
    })
}

fn same_event(record: &RuntimeEventRecord, input: &AppendRuntimeEvent) -> bool {
    record.aggregate_id == input.aggregate_id
        && record.aggregate_revision == input.aggregate_revision
        && record.actor_id == input.actor_id
        && record.session_id == input.session_id
        && record.event_type == input.event_type
        && record.schema_version == input.schema_version
        && record.occurred_at == input.occurred_at
        && record.correlation_id == input.correlation_id
        && record.causation_id == input.causation_id
        && record.payload_json == input.payload_json
        && record.visibility == input.visibility
}
