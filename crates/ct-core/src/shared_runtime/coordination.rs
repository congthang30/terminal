use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::{ContextStore, ThreadId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceConflictKind {
    OverlappingFileClaim,
    DuplicateActiveTask,
    ConflictingDecision,
    StaleTestEvidence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceConflictReport {
    pub kind: WorkspaceConflictKind,
    pub entity_ids: Vec<String>,
    pub file_path: Option<String>,
    pub summary: String,
}

impl ContextStore {
    pub fn expire_stale_file_claims(&mut self, now_ms: i64) -> Result<usize, ContextError> {
        if now_ms < 0 {
            return Err(ContextError::invalid("expiration timestamp invalid"));
        }
        let expired = self
            .conn
            .execute(
                "UPDATE file_claim SET revoked_ms=?1
                 WHERE revoked_ms IS NULL AND expires_ms<=?1",
                rusqlite::params![now_ms],
            )
            .map_err(map_sqlite_error)?;
        Ok(expired)
    }

    pub fn detect_workspace_conflicts(
        &self,
        thread_id: Option<&ThreadId>,
        now_ms: i64,
    ) -> Result<Vec<WorkspaceConflictReport>, ContextError> {
        let mut out = Vec::new();
        detect_overlapping_claims(self, thread_id, now_ms, &mut out)?;
        detect_duplicate_tasks(self, thread_id, &mut out)?;
        detect_conflicting_decisions(self, &mut out)?;
        detect_stale_tests(self, thread_id, &mut out)?;
        Ok(out)
    }
}

fn detect_overlapping_claims(
    store: &ContextStore,
    thread_id: Option<&ThreadId>,
    now_ms: i64,
    out: &mut Vec<WorkspaceConflictReport>,
) -> Result<(), ContextError> {
    let mut stmt = store
        .conn
        .prepare(
            "SELECT id,thread_id,owner_principal,display_path,path_key
             FROM file_claim
             WHERE revoked_ms IS NULL AND expires_ms>?1",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map(rusqlite::params![now_ms], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
            ))
        })
        .map_err(map_sqlite_error)?;
    let mut by_path: HashMap<String, Vec<(String, String, String)>> = HashMap::new();
    for row in rows {
        let (id, tid, holder, display_path, path_key) = row.map_err(map_sqlite_error)?;
        if let Some(filter) = thread_id
            && tid != filter.as_str()
        {
            continue;
        }
        by_path
            .entry(path_key)
            .or_default()
            .push((id, holder, display_path));
    }
    for (_, entries) in by_path {
        if entries.len() < 2 {
            continue;
        }
        let holders: std::collections::HashSet<&str> =
            entries.iter().map(|(_, h, _)| h.as_str()).collect();
        if holders.len() < 2 {
            continue;
        }
        let ids: Vec<String> = entries.iter().map(|(id, _, _)| id.clone()).collect();
        let file = entries[0].2.clone();
        out.push(WorkspaceConflictReport {
            kind: WorkspaceConflictKind::OverlappingFileClaim,
            entity_ids: ids,
            file_path: Some(file.clone()),
            summary: format!(
                "Multiple agents hold active advisory claims on '{file}' ({} holders).",
                holders.len()
            ),
        });
    }
    Ok(())
}

fn detect_duplicate_tasks(
    store: &ContextStore,
    thread_id: Option<&ThreadId>,
    out: &mut Vec<WorkspaceConflictReport>,
) -> Result<(), ContextError> {
    let mut stmt = store
        .conn
        .prepare(
            "SELECT id,thread_id,description FROM agent_task
             WHERE status NOT IN ('verified','disputed','cancelled','expired')",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(map_sqlite_error)?;
    let mut by_desc: HashMap<(String, String), Vec<String>> = HashMap::new();
    for row in rows {
        let (id, tid, desc) = row.map_err(map_sqlite_error)?;
        if let Some(filter) = thread_id
            && tid != filter.as_str()
        {
            continue;
        }
        let norm = desc.trim().to_ascii_lowercase();
        by_desc.entry((tid, norm)).or_default().push(id);
    }
    for ((_, desc), ids) in by_desc {
        if ids.len() >= 2 {
            out.push(WorkspaceConflictReport {
                kind: WorkspaceConflictKind::DuplicateActiveTask,
                entity_ids: ids,
                file_path: None,
                summary: format!("Duplicate active tasks share description '{desc}'."),
            });
        }
    }
    Ok(())
}

fn detect_conflicting_decisions(
    store: &ContextStore,
    out: &mut Vec<WorkspaceConflictReport>,
) -> Result<(), ContextError> {
    let mut stmt = store
        .conn
        .prepare(
            "SELECT edge_id,from_node_id,to_node_id FROM context_edge
             WHERE workspace_id=?1 AND relation_kind='conflicts_with'",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map([store.workspace_id().as_str()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(map_sqlite_error)?;
    for row in rows {
        let (edge_id, from_id, to_id) = row.map_err(map_sqlite_error)?;
        out.push(WorkspaceConflictReport {
            kind: WorkspaceConflictKind::ConflictingDecision,
            entity_ids: vec![edge_id, from_id.clone(), to_id.clone()],
            file_path: None,
            summary: format!("Conflicting context nodes detected: {from_id} <-> {to_id}."),
        });
    }
    Ok(())
}

fn detect_stale_tests(
    store: &ContextStore,
    thread_id: Option<&ThreadId>,
    out: &mut Vec<WorkspaceConflictReport>,
) -> Result<(), ContextError> {
    let mut stmt = store
        .conn
        .prepare(
            "SELECT test_id,thread_id,command_label FROM test_evidence
             WHERE workspace_id=?1 AND (evidence_state='stale' OR invalidated_ms IS NOT NULL)",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map([store.workspace_id().as_str()], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .map_err(map_sqlite_error)?;
    for row in rows {
        let (id, tid, cmd) = row.map_err(map_sqlite_error)?;
        if let Some(filter) = thread_id
            && tid.as_deref() != Some(filter.as_str())
        {
            continue;
        }
        out.push(WorkspaceConflictReport {
            kind: WorkspaceConflictKind::StaleTestEvidence,
            entity_ids: vec![id],
            file_path: None,
            summary: format!("Test evidence '{cmd}' is stale after subsequent code changes."),
        });
    }
    Ok(())
}
