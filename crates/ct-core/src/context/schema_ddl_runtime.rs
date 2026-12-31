pub const SCHEMA_V6_SQL: &str = r#"
CREATE TABLE agent_registry(
  agent_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  provider_id TEXT NOT NULL,
  display_name TEXT NOT NULL,
  created_ms INTEGER NOT NULL,
  is_enabled INTEGER NOT NULL DEFAULT 1 CHECK(is_enabled IN(0,1)),
  UNIQUE(workspace_id,agent_id),
  UNIQUE(workspace_id,agent_id,provider_id)
);
CREATE INDEX agent_registry_provider ON agent_registry(workspace_id,provider_id,is_enabled);
CREATE TABLE agent_instance(
  instance_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  agent_id TEXT NOT NULL,
  terminal_id TEXT NOT NULL,
  capabilities_json TEXT NOT NULL CHECK(json_valid(capabilities_json)),
  permission_scope_json TEXT NOT NULL CHECK(json_valid(permission_scope_json)),
  current_thread_id TEXT REFERENCES thread(id),
  current_task_id TEXT REFERENCES agent_task(id),
  last_seen_at INTEGER NOT NULL,
  last_delivered_revision INTEGER NOT NULL DEFAULT 0,
  last_acknowledged_revision INTEGER NOT NULL DEFAULT 0,
  runtime_status TEXT NOT NULL CHECK(runtime_status IN('starting','active','idle','disconnected','failed')),
  FOREIGN KEY(workspace_id,agent_id) REFERENCES agent_registry(workspace_id,agent_id),
  UNIQUE(workspace_id,instance_id),
  CHECK(last_acknowledged_revision<=last_delivered_revision)
);
CREATE INDEX agent_instance_workspace_status ON agent_instance(workspace_id,runtime_status,last_seen_at DESC);
CREATE TABLE runtime_session(
  session_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  instance_id TEXT NOT NULL,
  provider_id TEXT NOT NULL,
  provider_session_id TEXT CHECK(provider_session_id IS NULL OR length(provider_session_id)<=512),
  terminal_id TEXT NOT NULL,
  parent_session_id TEXT REFERENCES runtime_session(session_id),
  current_thread_id TEXT REFERENCES thread(id),
  current_task_id TEXT REFERENCES agent_task(id),
  native_identity_status TEXT NOT NULL CHECK(native_identity_status IN('unverified','verified','rejected')),
  started_at INTEGER NOT NULL,
  last_seen_at INTEGER NOT NULL,
  ended_at INTEGER,
  FOREIGN KEY(workspace_id,instance_id) REFERENCES agent_instance(workspace_id,instance_id),
  UNIQUE(workspace_id,session_id),
  UNIQUE(workspace_id,provider_id,provider_session_id),
  CHECK(last_seen_at>=started_at),
  CHECK(ended_at IS NULL OR ended_at>=started_at)
);
CREATE INDEX runtime_session_instance_recent ON runtime_session(instance_id,started_at DESC);
"#;
