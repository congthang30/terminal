pub const SCHEMA_V9_SQL: &str = r#"
CREATE VIRTUAL TABLE IF NOT EXISTS conversation_message_fts USING fts5(
  message_id UNINDEXED,
  conversation_id UNINDEXED,
  workspace_id UNINDEXED,
  role UNINDEXED,
  folded_body,
  raw_body,
  tokenize='unicode61 remove_diacritics 0'
);

CREATE TABLE runtime_checkpoint(
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  consumer_id TEXT NOT NULL CHECK(length(consumer_id)>0 AND length(consumer_id)<=160),
  last_sequence_no INTEGER NOT NULL CHECK(last_sequence_no>=0),
  updated_ms INTEGER NOT NULL CHECK(updated_ms>=0),
  PRIMARY KEY(workspace_id,consumer_id)
);

CREATE TABLE failed_runtime_event(
  failed_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  event_id TEXT REFERENCES runtime_event(event_id),
  consumer_id TEXT NOT NULL CHECK(length(consumer_id)>0 AND length(consumer_id)<=160),
  error_message TEXT NOT NULL CHECK(length(error_message)<=1024),
  retry_count INTEGER NOT NULL DEFAULT 0 CHECK(retry_count>=0),
  failed_ms INTEGER NOT NULL CHECK(failed_ms>=0),
  resolved_ms INTEGER
);
CREATE INDEX failed_runtime_event_open ON failed_runtime_event(workspace_id,resolved_ms,failed_ms DESC);

CREATE TABLE context_node(
  node_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  node_kind TEXT NOT NULL CHECK(node_kind IN(
    'workspace','agent','session','conversation','message','thread',
    'requirement','decision','analysis','task','implementation','file',
    'git_commit','review','issue','fix','test','artifact','summary'
  )),
  ref_id TEXT NOT NULL CHECK(length(ref_id)>0 AND length(ref_id)<=256),
  title TEXT NOT NULL CHECK(length(title)<=512),
  visibility TEXT NOT NULL CHECK(visibility IN('private','task_shared','thread_shared','workspace_shared','full_conversation_shared')),
  thread_id TEXT REFERENCES thread(id),
  owner_instance_id TEXT REFERENCES agent_instance(instance_id),
  created_ms INTEGER NOT NULL CHECK(created_ms>=0),
  invalidated_ms INTEGER,
  UNIQUE(workspace_id,node_kind,ref_id)
);
CREATE INDEX context_node_ws_kind ON context_node(workspace_id,node_kind,invalidated_ms);
CREATE INDEX context_node_ws_thread ON context_node(workspace_id,thread_id,created_ms DESC);

CREATE TABLE context_edge(
  edge_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  from_node_id TEXT NOT NULL REFERENCES context_node(node_id) ON DELETE CASCADE,
  to_node_id TEXT NOT NULL REFERENCES context_node(node_id) ON DELETE CASCADE,
  relation_kind TEXT NOT NULL CHECK(relation_kind IN(
    'belongs_to','created_by','replies_to','references','depends_on','implements',
    'modifies','reviews','identifies','fixes','verifies','supersedes','invalidates',
    'conflicts_with','derived_from','assigned_to','continues','handoff_to'
  )),
  evidence_ref TEXT CHECK(evidence_ref IS NULL OR length(evidence_ref)<=256),
  created_ms INTEGER NOT NULL CHECK(created_ms>=0),
  UNIQUE(workspace_id,from_node_id,to_node_id,relation_kind)
);
CREATE INDEX context_edge_from ON context_edge(workspace_id,from_node_id,relation_kind);
CREATE INDEX context_edge_to ON context_edge(workspace_id,to_node_id,relation_kind);

CREATE TABLE context_delivery(
  delivery_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  session_id TEXT REFERENCES runtime_session(session_id),
  instance_id TEXT NOT NULL REFERENCES agent_instance(instance_id),
  provider_id TEXT NOT NULL,
  delivery_method TEXT NOT NULL CHECK(delivery_method IN(
    'before_prompt_hook','session_start_context','structured_injection',
    'instruction_integration','provider_sdk','local_helper','mcp_retrieval',
    'shared_context_file','manual_handoff','unsupported'
  )),
  context_revision INTEGER NOT NULL CHECK(context_revision>=0),
  delivery_state TEXT NOT NULL CHECK(delivery_state IN(
    'available','retrieved','compiled','delivered','acknowledged','stale','failed','unsupported'
  )),
  token_estimate INTEGER NOT NULL CHECK(token_estimate>=0),
  source_refs_json TEXT NOT NULL CHECK(json_valid(source_refs_json)),
  delivered_ms INTEGER NOT NULL CHECK(delivered_ms>=0),
  updated_ms INTEGER NOT NULL CHECK(updated_ms>=delivered_ms)
);
CREATE INDEX context_delivery_instance ON context_delivery(workspace_id,instance_id,delivered_ms DESC);

CREATE TABLE context_acknowledgement(
  ack_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  delivery_id TEXT NOT NULL REFERENCES context_delivery(delivery_id) ON DELETE CASCADE,
  instance_id TEXT NOT NULL REFERENCES agent_instance(instance_id),
  context_revision INTEGER NOT NULL CHECK(context_revision>=0),
  understood_objective TEXT NOT NULL CHECK(length(understood_objective)<=1024),
  requirement_ids_json TEXT NOT NULL CHECK(json_valid(requirement_ids_json)),
  constraints_json TEXT NOT NULL CHECK(json_valid(constraints_json)),
  intended_files_json TEXT NOT NULL CHECK(json_valid(intended_files_json)),
  missing_context_json TEXT NOT NULL CHECK(json_valid(missing_context_json)),
  validation_status TEXT NOT NULL CHECK(validation_status IN('valid','warning','invalid')),
  validation_issues_json TEXT NOT NULL CHECK(json_valid(validation_issues_json)),
  acked_ms INTEGER NOT NULL CHECK(acked_ms>=0)
);
CREATE INDEX context_ack_delivery ON context_acknowledgement(workspace_id,delivery_id,acked_ms DESC);

CREATE TABLE test_evidence(
  test_id TEXT PRIMARY KEY NOT NULL,
  workspace_id TEXT NOT NULL REFERENCES workspace(id),
  thread_id TEXT REFERENCES thread(id),
  command_label TEXT NOT NULL CHECK(length(command_label)>0 AND length(command_label)<=256),
  exit_code INTEGER NOT NULL,
  git_head TEXT CHECK(git_head IS NULL OR length(git_head)<=128),
  tree_hash TEXT CHECK(tree_hash IS NULL OR length(tree_hash)<=128),
  summary TEXT NOT NULL CHECK(length(summary)<=2048),
  evidence_state TEXT NOT NULL CHECK(evidence_state IN(
    'agent_reported','git_observed','test_verified','review_verified',
    'user_approved','unverified','stale'
  )),
  executed_ms INTEGER NOT NULL CHECK(executed_ms>=0),
  invalidated_ms INTEGER
);
CREATE INDEX test_evidence_ws_thread ON test_evidence(workspace_id,thread_id,executed_ms DESC);

CREATE INDEX IF NOT EXISTS conversation_ws_activity ON conversation(workspace_id,deleted_ms,last_activity_ms DESC);
CREATE INDEX IF NOT EXISTS conversation_ws_provider ON conversation(workspace_id,provider_id,deleted_ms,last_activity_ms DESC);
CREATE INDEX IF NOT EXISTS conversation_msg_ws_role ON conversation_message(conversation_id,deleted_ms,role,sequence_no DESC);
CREATE INDEX IF NOT EXISTS runtime_event_ws_seq ON runtime_event(workspace_id,sequence_no);
"#;
