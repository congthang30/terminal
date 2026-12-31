pub const SCHEMA_V7_SQL: &str = r#"
CREATE TABLE conversation(
  conversation_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  session_id TEXT NOT NULL REFERENCES runtime_session(session_id),
  provider_id TEXT NOT NULL,
  provider_conversation_id TEXT CHECK(provider_conversation_id IS NULL OR length(provider_conversation_id)<=512),
  thread_id TEXT REFERENCES thread(id),
  sharing_scope TEXT NOT NULL CHECK(sharing_scope IN('private','task_shared','thread_shared','workspace_shared','full_conversation_shared')),
  started_ms INTEGER NOT NULL,
  last_activity_ms INTEGER NOT NULL,
  deleted_ms INTEGER,
  UNIQUE(workspace_id,conversation_id),
  UNIQUE(workspace_id,provider_id,provider_conversation_id),
  CHECK(last_activity_ms>=started_ms)
);
CREATE INDEX conversation_session_recent ON conversation(workspace_id,session_id,started_ms DESC);
CREATE TABLE conversation_message(
  message_id TEXT PRIMARY KEY NOT NULL,
  conversation_id TEXT NOT NULL REFERENCES conversation(conversation_id) ON DELETE CASCADE,
  session_id TEXT NOT NULL REFERENCES runtime_session(session_id),
  agent_instance_id TEXT REFERENCES agent_instance(instance_id),
  sequence_no INTEGER NOT NULL CHECK(sequence_no>=0),
  role TEXT NOT NULL CHECK(role IN('user','assistant','tool_summary')),
  source_timestamp_ms INTEGER,
  current_revision INTEGER NOT NULL CHECK(current_revision>0),
  delivery_state TEXT NOT NULL CHECK(delivery_state IN('available','retrieved','compiled','delivered','acknowledged','stale','failed','unsupported')),
  deleted_ms INTEGER,
  UNIQUE(conversation_id,sequence_no)
);
CREATE INDEX conversation_message_order ON conversation_message(conversation_id,sequence_no,message_id);
CREATE TABLE message_revision(
  message_id TEXT NOT NULL REFERENCES conversation_message(message_id) ON DELETE CASCADE,
  revision_no INTEGER NOT NULL CHECK(revision_no>0),
  body TEXT NOT NULL,
  completion_state TEXT NOT NULL CHECK(completion_state IN('partial','final','interrupted','edited','superseded')),
  capture_method TEXT NOT NULL CHECK(capture_method IN('native_hook','session_file','structured_stream','mcp_manual','shared_file','terminal_fallback','user_entry')),
  capture_confidence TEXT NOT NULL CHECK(capture_confidence IN('verified','high','ambiguous','low','unknown')),
  source_event_id TEXT,
  captured_ms INTEGER NOT NULL,
  PRIMARY KEY(message_id,revision_no)
);
CREATE INDEX message_revision_current ON message_revision(message_id,revision_no DESC);
CREATE INDEX message_revision_event ON message_revision(source_event_id);
CREATE TABLE capture_receipt(
  provider_id TEXT NOT NULL,
  session_id TEXT NOT NULL REFERENCES runtime_session(session_id),
  source_event_id TEXT NOT NULL,
  message_id TEXT NOT NULL,
  revision_no INTEGER NOT NULL,
  received_ms INTEGER NOT NULL,
  PRIMARY KEY(provider_id,session_id,source_event_id),
  FOREIGN KEY(message_id,revision_no) REFERENCES message_revision(message_id,revision_no)
);
CREATE INDEX capture_receipt_message ON capture_receipt(message_id,revision_no);
"#;
