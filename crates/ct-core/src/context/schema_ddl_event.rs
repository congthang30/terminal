pub const SCHEMA_V8_SQL: &str = r#"
CREATE TABLE runtime_event(
  event_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  sequence_no INTEGER NOT NULL CHECK(sequence_no>0),
  aggregate_id TEXT NOT NULL,
  aggregate_revision INTEGER NOT NULL CHECK(aggregate_revision>0),
  actor_id TEXT,
  session_id TEXT REFERENCES runtime_session(session_id),
  event_type TEXT NOT NULL CHECK(length(event_type)>0 AND length(event_type)<=96),
  schema_version INTEGER NOT NULL CHECK(schema_version>0),
  occurred_ms INTEGER NOT NULL,
  correlation_id TEXT,
  causation_id TEXT,
  idempotency_key TEXT,
  payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
  visibility TEXT NOT NULL CHECK(visibility IN('private','task_shared','thread_shared','workspace_shared','full_conversation_shared')),
  UNIQUE(workspace_id,sequence_no),
  UNIQUE(workspace_id,idempotency_key)
);
CREATE INDEX runtime_event_aggregate_order ON runtime_event(workspace_id,aggregate_id,aggregate_revision);
CREATE INDEX runtime_event_type_order ON runtime_event(workspace_id,event_type,sequence_no);
"#;
