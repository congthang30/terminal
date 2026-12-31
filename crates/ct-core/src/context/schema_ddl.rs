pub const SCHEMA_V1_SQL: &str = r#"
CREATE TABLE workspace(
  singleton INTEGER PRIMARY KEY CHECK(singleton=1),
  id TEXT NOT NULL UNIQUE,
  store_epoch TEXT NOT NULL,
  policy_epoch INTEGER NOT NULL,
  enabled INTEGER NOT NULL CHECK(enabled IN(0,1)),
  current_revision INTEGER NOT NULL DEFAULT 0 CHECK(current_revision>=0)
);
CREATE TABLE thread(
  id TEXT PRIMARY KEY NOT NULL,
  title TEXT NOT NULL,
  archived INTEGER NOT NULL DEFAULT 0 CHECK(archived IN(0,1)),
  last_changed_revision INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE grant_binding(
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT NOT NULL REFERENCES thread(id),
  principal TEXT NOT NULL,
  instance_id TEXT NOT NULL,
  connection_id TEXT NOT NULL,
  conversation_key TEXT,
  binding_epoch INTEGER NOT NULL,
  policy_epoch INTEGER NOT NULL,
  scope_json TEXT NOT NULL CHECK(json_valid(scope_json)),
  expires_ms INTEGER NOT NULL,
  revoked_ms INTEGER,
  UNIQUE(thread_id,id)
);
CREATE INDEX grant_connection ON grant_binding(connection_id,expires_ms);
CREATE TABLE entry(
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT NOT NULL REFERENCES thread(id),
  binding_id TEXT,
  author TEXT NOT NULL,
  source TEXT NOT NULL,
  source_turn TEXT,
  series TEXT NOT NULL,
  version INTEGER NOT NULL CHECK(version>0),
  kind TEXT NOT NULL,
  body TEXT,
  metadata TEXT,
  created_ms INTEGER NOT NULL,
  created_revision INTEGER NOT NULL,
  changed_revision INTEGER NOT NULL,
  deleted_revision INTEGER,
  lifecycle TEXT NOT NULL DEFAULT 'effective'
    CHECK(lifecycle IN('effective','superseded','deleted')),
  freshness TEXT NOT NULL DEFAULT 'valid'
    CHECK(freshness IN('valid','potential','stale')),
  verification_status TEXT NOT NULL DEFAULT 'reported'
    CHECK(verification_status IN('reported','observed','snapshot','human')),
  UNIQUE(thread_id,id),
  UNIQUE(thread_id,series,version),
  FOREIGN KEY(thread_id,binding_id) REFERENCES grant_binding(thread_id,id),
  CHECK(changed_revision>=created_revision),
  CHECK((lifecycle='deleted' AND deleted_revision IS NOT NULL AND deleted_revision=changed_revision
         AND body IS NULL AND metadata IS NULL)
     OR (lifecycle<>'deleted' AND deleted_revision IS NULL AND body IS NOT NULL
         AND metadata IS NOT NULL AND json_valid(metadata)))
);
CREATE UNIQUE INDEX one_head ON entry(thread_id,series) WHERE lifecycle='effective';
CREATE INDEX lookup ON entry(thread_id,kind,author,created_revision DESC,id);
CREATE INDEX timeline ON entry(thread_id,created_revision DESC,id);
CREATE TABLE link(
  thread_id TEXT NOT NULL,
  child TEXT NOT NULL,
  parent TEXT NOT NULL,
  relation TEXT NOT NULL CHECK(relation IN('depends','history','supersedes')),
  PRIMARY KEY(thread_id,child,parent,relation),
  CHECK(child<>parent),
  FOREIGN KEY(thread_id,child) REFERENCES entry(thread_id,id),
  FOREIGN KEY(thread_id,parent) REFERENCES entry(thread_id,id)
);
CREATE INDEX affected ON link(thread_id,parent,relation);
CREATE TABLE receipt(
  thread_id TEXT NOT NULL,
  principal TEXT NOT NULL,
  namespace TEXT NOT NULL,
  operation_key TEXT NOT NULL,
  digest TEXT NOT NULL,
  entry_id TEXT NOT NULL,
  committed_revision INTEGER NOT NULL,
  created_ms INTEGER NOT NULL,
  PRIMARY KEY(thread_id,principal,namespace,operation_key),
  FOREIGN KEY(thread_id,entry_id) REFERENCES entry(thread_id,id)
);
CREATE INDEX candidate ON receipt(thread_id,principal,digest,created_ms);
CREATE TABLE change_notice(
  workspace_revision INTEGER NOT NULL,
  ordinal INTEGER NOT NULL CHECK(ordinal>=0),
  thread_id TEXT REFERENCES thread(id),
  entity_id TEXT NOT NULL,
  kind TEXT NOT NULL,
  PRIMARY KEY(workspace_revision,ordinal)
);
CREATE TRIGGER sequential_version BEFORE INSERT ON entry
WHEN NEW.version<>1+COALESCE((SELECT MAX(version) FROM entry
 WHERE thread_id=NEW.thread_id AND series=NEW.series),0)
BEGIN SELECT RAISE(ABORT,'version gap'); END;
CREATE TRIGGER immutable_entry BEFORE UPDATE ON entry
WHEN OLD.lifecycle='deleted' OR NEW.id<>OLD.id OR NEW.thread_id<>OLD.thread_id
 OR NEW.series<>OLD.series OR NEW.version<>OLD.version OR NEW.created_revision<>OLD.created_revision
 OR NEW.created_ms<>OLD.created_ms OR NEW.kind<>OLD.kind OR NEW.author<>OLD.author
 OR NEW.binding_id IS NOT OLD.binding_id OR NEW.source<>OLD.source
 OR (OLD.lifecycle='superseded' AND NEW.lifecycle='effective')
 OR (NEW.lifecycle<>'deleted' AND (NEW.body IS NOT OLD.body OR NEW.metadata IS NOT OLD.metadata
                                  OR NEW.source_turn IS NOT OLD.source_turn))
BEGIN SELECT RAISE(ABORT,'immutable entry'); END;
"#;

pub const SCHEMA_V2_SQL: &str = r#"
CREATE TABLE evidence_snapshot(
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT NOT NULL REFERENCES thread(id),
  worktree_key TEXT NOT NULL,
  branch TEXT,
  base_commit TEXT,
  fingerprint_sha256 TEXT NOT NULL,
  is_incomplete INTEGER NOT NULL CHECK(is_incomplete IN(0,1)),
  is_unstable INTEGER NOT NULL CHECK(is_unstable IN(0,1)),
  payload_json TEXT NOT NULL CHECK(json_valid(payload_json)),
  created_ms INTEGER NOT NULL,
  created_revision INTEGER NOT NULL
);
CREATE INDEX snapshot_thread ON evidence_snapshot(thread_id, created_revision DESC);
CREATE TABLE file_claim(
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT NOT NULL REFERENCES thread(id),
  worktree_key TEXT NOT NULL,
  path_key TEXT NOT NULL,
  display_path TEXT NOT NULL,
  owner_principal TEXT NOT NULL,
  task_id TEXT,
  fencing_epoch INTEGER NOT NULL,
  expires_ms INTEGER NOT NULL,
  revoked_ms INTEGER,
  created_revision INTEGER NOT NULL
);
CREATE UNIQUE INDEX active_file_claim ON file_claim(worktree_key, path_key)
  WHERE revoked_ms IS NULL;
"#;

pub const SCHEMA_V3_SQL: &str = r#"
CREATE TABLE agent_task(
  id TEXT PRIMARY KEY NOT NULL,
  thread_id TEXT NOT NULL REFERENCES thread(id),
  parent_task_id TEXT REFERENCES agent_task(id),
  lineage_root_id TEXT NOT NULL,
  hop_depth INTEGER NOT NULL CHECK(hop_depth>=0),
  dedupe_key TEXT,
  source_principal TEXT NOT NULL,
  target_principal TEXT NOT NULL,
  target_instance TEXT,
  description TEXT NOT NULL,
  priority TEXT NOT NULL,
  context_refs_json TEXT NOT NULL CHECK(json_valid(context_refs_json)),
  artifact_refs_json TEXT NOT NULL CHECK(json_valid(artifact_refs_json)),
  expected_output TEXT,
  acceptance_criteria TEXT,
  status TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 1,
  active_fencing_token INTEGER NOT NULL DEFAULT 0,
  lease_expires_ms INTEGER,
  cancel_requested INTEGER NOT NULL DEFAULT 0 CHECK(cancel_requested IN(0,1)),
  result_entry_id TEXT,
  review_entry_id TEXT,
  created_ms INTEGER NOT NULL,
  expires_ms INTEGER NOT NULL,
  updated_revision INTEGER NOT NULL
);
CREATE UNIQUE INDEX task_dedupe ON agent_task(thread_id, dedupe_key)
  WHERE dedupe_key IS NOT NULL;
CREATE TABLE task_attempt(
  id TEXT PRIMARY KEY NOT NULL,
  task_id TEXT NOT NULL REFERENCES agent_task(id),
  owner_principal TEXT NOT NULL,
  fencing_token INTEGER NOT NULL,
  is_active INTEGER NOT NULL CHECK(is_active IN(0,1)),
  lease_expires_ms INTEGER NOT NULL,
  created_ms INTEGER NOT NULL
);
CREATE UNIQUE INDEX one_active_attempt ON task_attempt(task_id) WHERE is_active=1;
CREATE TABLE task_event(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  task_id TEXT NOT NULL REFERENCES agent_task(id),
  actor_principal TEXT NOT NULL,
  from_status TEXT,
  to_status TEXT NOT NULL,
  fencing_token INTEGER NOT NULL,
  note TEXT,
  created_ms INTEGER NOT NULL,
  workspace_revision INTEGER NOT NULL
);
"#;

pub const SCHEMA_V4_SQL: &str = r#"
CREATE VIRTUAL TABLE entry_fts USING fts5(
  entry_id UNINDEXED,
  thread_id UNINDEXED,
  title_folded,
  summary_folded,
  tags_folded,
  files_folded,
  body_folded,
  tokenize='unicode61 remove_diacritics 2'
);
CREATE TABLE thread_summary_cache(
  thread_id TEXT PRIMARY KEY NOT NULL REFERENCES thread(id),
  through_revision INTEGER NOT NULL,
  source_ids_json TEXT NOT NULL CHECK(json_valid(source_ids_json)),
  summary_json TEXT NOT NULL CHECK(json_valid(summary_json)),
  generated_ms INTEGER NOT NULL
);
"#;

pub const SCHEMA_V5_SQL: &str = r#"
CREATE TABLE auto_publish_policy(
  provider_id TEXT PRIMARY KEY NOT NULL,
  enabled INTEGER NOT NULL DEFAULT 0 CHECK(enabled IN(0,1)),
  kill_switch_active INTEGER NOT NULL DEFAULT 0 CHECK(kill_switch_active IN(0,1)),
  allowed_versions_json TEXT NOT NULL CHECK(json_valid(allowed_versions_json)),
  thread_id TEXT REFERENCES thread(id),
  expected_conversation TEXT,
  allowed_kind TEXT NOT NULL DEFAULT 'analysis',
  grant_id TEXT REFERENCES grant_binding(id),
  connection_id TEXT,
  expires_ms INTEGER NOT NULL DEFAULT 0,
  last_publish_ms INTEGER,
  last_publish_ref TEXT,
  last_reject_ms INTEGER,
  last_reject_reason TEXT,
  updated_revision INTEGER NOT NULL DEFAULT 0
);
"#;
