use std::collections::{HashSet, VecDeque};

use rusqlite::OptionalExtension;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::{AgentInstanceId, ContextStore, ThreadId};
use crate::shared_runtime::conversations::can_read_conversation_scope;

use super::store::{parse_scope, read_node_conn};
use super::types::{
    ContextEdgeRecord, ContextNodeKind, ContextNodeRecord, ContextRelationKind, GraphTraversalNode,
    GraphTraversalQuery, GraphTraversalResult, MAX_GRAPH_DEPTH, MAX_GRAPH_NODES,
    StaleDependencyFinding, TraversalDirection,
};

impl ContextStore {
    pub fn traverse_context_graph(
        &self,
        query: GraphTraversalQuery,
    ) -> Result<GraphTraversalResult, ContextError> {
        let reader = load_graph_reader_scope(self, &query.requesting_instance_id)?;
        let ws = self.workspace_id().clone();
        let start = read_node_conn(&self.conn, &ws, &query.start_node_id)?;
        if !is_node_authorized(&start, &query.requesting_instance_id, &reader) {
            return Err(ContextError::denied(
                "agent is not authorized to access starting context node",
            ));
        }
        let max_depth = query.max_depth.min(MAX_GRAPH_DEPTH);
        let max_nodes = query.max_nodes.clamp(1, MAX_GRAPH_NODES);
        let mut visited: HashSet<String> = HashSet::new();
        let mut seen_edges: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<(String, usize)> = VecDeque::new();
        let mut nodes = vec![GraphTraversalNode {
            node: start.clone(),
            depth: 0,
            via_relation: None,
        }];
        let mut edges = Vec::new();
        let mut truncated = false;
        visited.insert(start.node_id.clone());
        queue.push_back((start.node_id, 0));

        while let Some((cur_id, depth)) = queue.pop_front() {
            if depth >= max_depth {
                continue;
            }
            let neighbor_edges =
                load_neighbor_edges(&self.conn, ws.as_str(), &cur_id, query.direction)?;
            for edge in neighbor_edges {
                if let Some(ref allowed) = query.relations
                    && !allowed.contains(&edge.relation_kind)
                {
                    continue;
                }
                let next_id = if edge.from_node_id == cur_id {
                    edge.to_node_id.clone()
                } else {
                    edge.from_node_id.clone()
                };
                let next_node = read_node_conn(&self.conn, &ws, &next_id)?;
                if !is_node_authorized(&next_node, &query.requesting_instance_id, &reader) {
                    continue;
                }
                if seen_edges.insert(edge.edge_id.clone()) {
                    edges.push(edge.clone());
                }
                if visited.contains(&next_id) {
                    continue;
                }
                if nodes.len() >= max_nodes {
                    truncated = true;
                    break;
                }
                visited.insert(next_id.clone());
                nodes.push(GraphTraversalNode {
                    node: next_node,
                    depth: depth + 1,
                    via_relation: Some(edge.relation_kind),
                });
                queue.push_back((next_id, depth + 1));
            }
            if truncated {
                break;
            }
        }
        Ok(GraphTraversalResult {
            nodes,
            edges,
            truncated,
        })
    }

    pub fn detect_stale_dependencies(
        &self,
        start_node_id: &str,
        requesting_instance_id: &AgentInstanceId,
    ) -> Result<Vec<StaleDependencyFinding>, ContextError> {
        let traversed = self.traverse_context_graph(GraphTraversalQuery {
            start_node_id: start_node_id.to_string(),
            requesting_instance_id: requesting_instance_id.clone(),
            direction: TraversalDirection::Outgoing,
            relations: Some(vec![
                ContextRelationKind::DependsOn,
                ContextRelationKind::Implements,
                ContextRelationKind::DerivedFrom,
                ContextRelationKind::References,
                ContextRelationKind::Reviews,
            ]),
            max_depth: 5,
            max_nodes: 100,
        })?;
        let mut findings = Vec::new();
        for item in traversed.nodes.into_iter().skip(1) {
            let superseding: Option<String> = self
                .conn
                .query_row(
                    "SELECT from_node_id FROM context_edge
                     WHERE workspace_id=?1 AND to_node_id=?2
                       AND relation_kind IN ('supersedes','invalidates')
                     ORDER BY created_ms DESC LIMIT 1",
                    rusqlite::params![self.workspace_id().as_str(), item.node.node_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(map_sqlite_error)?;
            if item.node.invalidated_ms.is_some() || superseding.is_some() {
                findings.push(StaleDependencyFinding {
                    node_id: item.node.node_id,
                    node_kind: item.node.node_kind,
                    ref_id: item.node.ref_id,
                    reason: if superseding.is_some() {
                        "dependency superseded or invalidated".into()
                    } else {
                        "dependency marked invalidated".into()
                    },
                    superseded_by: superseding,
                });
            }
        }
        Ok(findings)
    }

    pub fn list_authorized_nodes_by_kind(
        &self,
        kind: ContextNodeKind,
        requesting_instance_id: &AgentInstanceId,
        thread_id: Option<&ThreadId>,
        limit: usize,
    ) -> Result<Vec<ContextNodeRecord>, ContextError> {
        let reader = load_graph_reader_scope(self, requesting_instance_id)?;
        let ws = self.workspace_id().clone();
        let mut stmt = self
            .conn
            .prepare(
                "SELECT node_id,node_kind,ref_id,title,visibility,thread_id,owner_instance_id,created_ms,invalidated_ms
                 FROM context_node WHERE workspace_id=?1 AND node_kind=?2
                 ORDER BY created_ms DESC LIMIT ?3",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(
                rusqlite::params![ws.as_str(), kind.as_str(), limit.clamp(1, 200) as i64],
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
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
            if let Some(tid) = thread_id
                && r.5.as_deref() != Some(tid.as_str())
            {
                continue;
            }
            let node = ContextNodeRecord {
                node_id: r.0,
                workspace_id: ws.clone(),
                node_kind: ContextNodeKind::parse(&r.1)?,
                ref_id: r.2,
                title: r.3,
                visibility: parse_scope(&r.4)?,
                thread_id: r.5.map(ThreadId::parse).transpose()?,
                owner_instance_id: r.6.map(AgentInstanceId::parse).transpose()?,
                created_ms: r.7,
                invalidated_ms: r.8,
            };
            if is_node_authorized(&node, requesting_instance_id, &reader) {
                out.push(node);
            }
        }
        Ok(out)
    }
}

fn load_graph_reader_scope(
    store: &ContextStore,
    requesting_instance_id: &AgentInstanceId,
) -> Result<(String, Option<String>), ContextError> {
    let row: Option<(String, Option<String>)> = store
        .conn
        .query_row(
            "SELECT permission_scope_json,current_thread_id FROM agent_instance
             WHERE workspace_id=?1 AND instance_id=?2",
            rusqlite::params![
                store.workspace_id().as_str(),
                requesting_instance_id.as_str()
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(map_sqlite_error)?;
    let Some((perm_json, thread_id)) = row else {
        return Err(ContextError::denied("requesting agent is unavailable"));
    };
    let scope: String = serde_json::from_str(&perm_json)
        .map_err(|_| ContextError::incompatible("stored agent permission scope invalid"))?;
    Ok((scope, thread_id))
}

fn is_node_authorized(
    node: &ContextNodeRecord,
    requester: &AgentInstanceId,
    reader: &(String, Option<String>),
) -> bool {
    let owner = node
        .owner_instance_id
        .as_ref()
        .map_or("", AgentInstanceId::as_str);
    can_read_conversation_scope(
        owner,
        requester.as_str(),
        node.visibility,
        node.thread_id.as_ref().map(ThreadId::as_str),
        &reader.0,
        reader.1.as_deref(),
    )
}

fn load_neighbor_edges(
    conn: &rusqlite::Connection,
    workspace_id: &str,
    node_id: &str,
    direction: TraversalDirection,
) -> Result<Vec<ContextEdgeRecord>, ContextError> {
    let sql = match direction {
        TraversalDirection::Outgoing => {
            "SELECT edge_id,from_node_id,to_node_id,relation_kind,evidence_ref,created_ms
             FROM context_edge WHERE workspace_id=?1 AND from_node_id=?2 ORDER BY created_ms ASC"
        }
        TraversalDirection::Incoming => {
            "SELECT edge_id,from_node_id,to_node_id,relation_kind,evidence_ref,created_ms
             FROM context_edge WHERE workspace_id=?1 AND to_node_id=?2 ORDER BY created_ms ASC"
        }
        TraversalDirection::Both => {
            "SELECT edge_id,from_node_id,to_node_id,relation_kind,evidence_ref,created_ms
             FROM context_edge WHERE workspace_id=?1 AND (from_node_id=?2 OR to_node_id=?2)
             ORDER BY created_ms ASC"
        }
    };
    let mut stmt = conn.prepare(sql).map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map(rusqlite::params![workspace_id, node_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<String>>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })
        .map_err(map_sqlite_error)?;
    let ws = crate::context::WorkspaceId::parse(workspace_id)?;
    let mut out = Vec::new();
    for row in rows {
        let r = row.map_err(map_sqlite_error)?;
        out.push(ContextEdgeRecord {
            edge_id: r.0,
            workspace_id: ws.clone(),
            from_node_id: r.1,
            to_node_id: r.2,
            relation_kind: ContextRelationKind::parse(&r.3)?,
            evidence_ref: r.4,
            created_ms: r.5,
        });
    }
    Ok(out)
}
