use rusqlite::OptionalExtension;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::generate_opaque_id;
use crate::context::{AgentInstanceId, ContextStore, ThreadId, WorkspaceId};
use crate::shared_runtime::conversations::ConversationSharingScope;
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};

use super::types::{
    ContextEdgeRecord, ContextNodeKind, ContextNodeRecord, ContextRelationKind, RegisterEdgeInput,
    RegisterNodeInput,
};

impl ContextStore {
    pub fn register_context_node(
        &mut self,
        input: RegisterNodeInput,
    ) -> Result<ContextNodeRecord, ContextError> {
        if input.ref_id.is_empty()
            || input.ref_id.len() > 256
            || input.title.len() > 512
            || input.created_ms < 0
        {
            return Err(ContextError::invalid("context node fields invalid"));
        }
        let ws = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT node_id FROM context_node WHERE workspace_id=?1 AND node_kind=?2 AND ref_id=?3",
                rusqlite::params![ws.as_str(), input.node_kind.as_str(), input.ref_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        let node_id =
            if let Some(id) = existing {
                tx.execute(
                "UPDATE context_node SET title=?1,visibility=?2,thread_id=COALESCE(?3,thread_id)
                 WHERE workspace_id=?4 AND node_id=?5",
                rusqlite::params![
                    input.title,
                    visibility_str(input.visibility),
                    input.thread_id.as_ref().map(ThreadId::as_str),
                    ws.as_str(),
                    id
                ],
            )
            .map_err(map_sqlite_error)?;
                id
            } else {
                let id = generate_opaque_id("cnd", 10)?;
                tx.execute(
                "INSERT INTO context_node(node_id,workspace_id,node_kind,ref_id,title,visibility,
                 thread_id,owner_instance_id,created_ms) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                rusqlite::params![
                    id,
                    ws.as_str(),
                    input.node_kind.as_str(),
                    input.ref_id,
                    input.title,
                    visibility_str(input.visibility),
                    input.thread_id.as_ref().map(ThreadId::as_str),
                    input.owner_instance_id.as_ref().map(AgentInstanceId::as_str),
                    input.created_ms
                ],
            )
            .map_err(map_sqlite_error)?;
                id
            };
        let record = read_node_conn(&tx, &ws, &node_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(record)
    }

    pub fn register_context_edge(
        &mut self,
        input: RegisterEdgeInput,
    ) -> Result<ContextEdgeRecord, ContextError> {
        if input.from_node_id == input.to_node_id || input.created_ms < 0 {
            return Err(ContextError::invalid("context edge cannot self-loop"));
        }
        if input.evidence_ref.as_ref().is_some_and(|e| e.len() > 256) {
            return Err(ContextError::invalid("context edge evidence ref too long"));
        }
        let ws = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let _from = read_node_conn(&tx, &ws, &input.from_node_id)?;
        let _to = read_node_conn(&tx, &ws, &input.to_node_id)?;
        let existing: Option<String> = tx
            .query_row(
                "SELECT edge_id FROM context_edge
                 WHERE workspace_id=?1 AND from_node_id=?2 AND to_node_id=?3 AND relation_kind=?4",
                rusqlite::params![
                    ws.as_str(),
                    input.from_node_id,
                    input.to_node_id,
                    input.relation_kind.as_str()
                ],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        let edge_id = if let Some(id) = existing {
            id
        } else {
            let id = generate_opaque_id("ced", 10)?;
            tx.execute(
                "INSERT INTO context_edge(edge_id,workspace_id,from_node_id,to_node_id,relation_kind,evidence_ref,created_ms)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)",
                rusqlite::params![
                    id,
                    ws.as_str(),
                    input.from_node_id,
                    input.to_node_id,
                    input.relation_kind.as_str(),
                    input.evidence_ref,
                    input.created_ms
                ],
            )
            .map_err(map_sqlite_error)?;
            id
        };
        if matches!(
            input.relation_kind,
            ContextRelationKind::Supersedes | ContextRelationKind::Invalidates
        ) {
            tx.execute(
                "UPDATE context_node SET invalidated_ms=COALESCE(invalidated_ms,?1)
                 WHERE workspace_id=?2 AND node_id=?3",
                rusqlite::params![input.created_ms, ws.as_str(), input.to_node_id],
            )
            .map_err(map_sqlite_error)?;
            let payload = serde_json::json!({
                "from_node_id": input.from_node_id,
                "to_node_id": input.to_node_id,
                "relation": input.relation_kind.as_str(),
            })
            .to_string();
            append_runtime_event_tx(
                &tx,
                &ws,
                AppendRuntimeEvent {
                    aggregate_id: input.to_node_id.clone(),
                    aggregate_revision: 1,
                    actor_id: None,
                    session_id: None,
                    event_type: "ContextInvalidated".into(),
                    schema_version: 1,
                    occurred_at: input.created_ms,
                    correlation_id: Some(edge_id.clone()),
                    causation_id: None,
                    idempotency_key: Some(format!("ctx-invalidated:{edge_id}")),
                    payload_json: payload,
                    visibility: EventVisibility::WorkspaceShared,
                },
            )?;
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(ContextEdgeRecord {
            edge_id,
            workspace_id: ws,
            from_node_id: input.from_node_id,
            to_node_id: input.to_node_id,
            relation_kind: input.relation_kind,
            evidence_ref: input.evidence_ref,
            created_ms: input.created_ms,
        })
    }

    pub fn get_context_node(&self, node_id: &str) -> Result<ContextNodeRecord, ContextError> {
        read_node_conn(&self.conn, self.workspace_id(), node_id)
    }

    pub fn find_context_node(
        &self,
        node_kind: ContextNodeKind,
        ref_id: &str,
    ) -> Result<Option<ContextNodeRecord>, ContextError> {
        let id: Option<String> = self
            .conn
            .query_row(
                "SELECT node_id FROM context_node WHERE workspace_id=?1 AND node_kind=?2 AND ref_id=?3",
                rusqlite::params![self.workspace_id().as_str(), node_kind.as_str(), ref_id],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        id.map(|nid| read_node_conn(&self.conn, self.workspace_id(), &nid))
            .transpose()
    }
}

pub(super) fn read_node_conn(
    conn: &rusqlite::Connection,
    ws: &WorkspaceId,
    node_id: &str,
) -> Result<ContextNodeRecord, ContextError> {
    let row = conn
        .query_row(
            "SELECT node_id,node_kind,ref_id,title,visibility,thread_id,owner_instance_id,created_ms,invalidated_ms
             FROM context_node WHERE workspace_id=?1 AND node_id=?2",
            rusqlite::params![ws.as_str(), node_id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<String>>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, Option<i64>>(8)?,
                ))
            },
        )
        .optional()
        .map_err(map_sqlite_error)?
        .ok_or_else(|| ContextError::not_found("context node not found"))?;
    Ok(ContextNodeRecord {
        node_id: row.0,
        workspace_id: ws.clone(),
        node_kind: ContextNodeKind::parse(&row.1)?,
        ref_id: row.2,
        title: row.3,
        visibility: parse_scope(&row.4)?,
        thread_id: row.5.map(ThreadId::parse).transpose()?,
        owner_instance_id: row.6.map(AgentInstanceId::parse).transpose()?,
        created_ms: row.7,
        invalidated_ms: row.8,
    })
}

fn visibility_str(scope: ConversationSharingScope) -> &'static str {
    match scope {
        ConversationSharingScope::Private => "private",
        ConversationSharingScope::TaskShared => "task_shared",
        ConversationSharingScope::ThreadShared => "thread_shared",
        ConversationSharingScope::WorkspaceShared => "workspace_shared",
        ConversationSharingScope::FullConversationShared => "full_conversation_shared",
    }
}

pub(super) fn parse_scope(raw: &str) -> Result<ConversationSharingScope, ContextError> {
    match raw {
        "private" => Ok(ConversationSharingScope::Private),
        "task_shared" => Ok(ConversationSharingScope::TaskShared),
        "thread_shared" => Ok(ConversationSharingScope::ThreadShared),
        "workspace_shared" => Ok(ConversationSharingScope::WorkspaceShared),
        "full_conversation_shared" => Ok(ConversationSharingScope::FullConversationShared),
        _ => Err(ContextError::incompatible("stored node visibility invalid")),
    }
}
