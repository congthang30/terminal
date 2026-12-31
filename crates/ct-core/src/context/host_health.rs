use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::host::SharedStateRuntime;
use crate::context::identity::WorkspaceId;
use crate::context::schema::read_user_version;
use crate::context::store::ContextStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct RuntimeConfig {
    pub mcp_enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeHealthReport {
    pub workspace_id: WorkspaceId,
    pub workspace_enabled: bool,
    pub workspace_revision: i64,
    pub schema_version: i32,
    pub mcp_enabled: bool,
    pub ipc_running: bool,
    pub active_workers: usize,
    pub registered_agents: usize,
    pub active_sessions: usize,
    pub conversation_count: usize,
    pub indexed_message_count: usize,
    pub latest_event_sequence: i64,
    pub unresolved_failed_events: usize,
    pub storage_bytes: u64,
    pub is_sqlite_integrity_ok: bool,
}

impl ContextStore {
    pub fn collect_health_metrics(
        &self,
        mcp_enabled: bool,
        ipc_running: bool,
        active_workers: usize,
    ) -> Result<RuntimeHealthReport, ContextError> {
        let ws = self.workspace_state()?;
        let schema_version = read_user_version(&self.conn)?;
        let ws_id = self.workspace_id().as_str();
        let registered_agents = count_query(
            &self.conn,
            "SELECT COUNT(*) FROM agent_instance WHERE workspace_id=?1",
            ws_id,
        )?;
        let active_sessions = count_query(
            &self.conn,
            "SELECT COUNT(*) FROM runtime_session WHERE workspace_id=?1 AND ended_at IS NULL",
            ws_id,
        )?;
        let conversation_count = count_query(
            &self.conn,
            "SELECT COUNT(*) FROM conversation WHERE workspace_id=?1 AND deleted_ms IS NULL",
            ws_id,
        )?;
        let indexed_message_count = count_query(
            &self.conn,
            "SELECT COUNT(*) FROM conversation_message_fts WHERE workspace_id=?1",
            ws_id,
        )?;
        let latest_event_sequence: i64 = self
            .conn
            .query_row(
                "SELECT COALESCE(MAX(sequence_no),0) FROM runtime_event WHERE workspace_id=?1",
                [ws_id],
                |row| row.get(0),
            )
            .map_err(map_sqlite_error)?;
        let unresolved_failed_events = count_query(
            &self.conn,
            "SELECT COUNT(*) FROM failed_runtime_event WHERE workspace_id=?1 AND resolved_ms IS NULL",
            ws_id,
        )?;
        let integrity: String = self
            .conn
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .map_err(map_sqlite_error)?;
        Ok(RuntimeHealthReport {
            workspace_id: ws.id,
            workspace_enabled: ws.enabled,
            workspace_revision: ws.current_revision,
            schema_version,
            mcp_enabled,
            ipc_running,
            active_workers,
            registered_agents,
            active_sessions,
            conversation_count,
            indexed_message_count,
            latest_event_sequence,
            unresolved_failed_events,
            storage_bytes: self.storage_usage().total_bytes,
            is_sqlite_integrity_ok: integrity == "ok",
        })
    }
}

impl SharedStateRuntime {
    pub fn is_mcp_enabled(&self) -> bool {
        self.mcp_enabled.load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn is_workspace_mcp_enabled(&self, workspace_id: &WorkspaceId) -> bool {
        if let Ok(set) = self.mcp_enabled_workspaces.lock()
            && !set.is_empty()
        {
            return set.contains(workspace_id);
        }
        self.is_mcp_enabled()
    }

    pub fn set_workspace_mcp_enabled(
        &self,
        workspace_id: &WorkspaceId,
        db_path: Option<&Path>,
        enabled: bool,
    ) -> Result<(), ContextError> {
        let _lc = self
            .lifecycle_lock
            .lock()
            .map_err(|_| ContextError::busy("lifecycle lock poisoned"))?;
        if enabled {
            if let Ok(mut set) = self.mcp_enabled_workspaces.lock() {
                set.insert(workspace_id.clone());
            }
            self.mcp_enabled
                .store(true, std::sync::atomic::Ordering::Release);
            let has_enabled = self.enabled_workspaces.lock().is_ok_and(|m| !m.is_empty());
            if has_enabled {
                self.ensure_ipc_started()?;
            }
            return Ok(());
        }
        let still_any_mcp = self
            .mcp_enabled_workspaces
            .lock()
            .map(|mut set| {
                set.remove(workspace_id);
                !set.is_empty()
            })
            .unwrap_or(false);
        let mut revoke_err = None;
        if let Some(path) = db_path
            && let Err(err) = self.run_on_workspace(workspace_id, path, 256, |store| {
                store.revoke_all_active_grants()
            })
        {
            revoke_err = Some(err);
        }
        if let Ok(mut reg) = self.registry.lock() {
            reg.revoke_workspace_connections(workspace_id);
            if !still_any_mcp {
                reg.close_manual_pair_window();
            }
        }
        if !still_any_mcp {
            self.mcp_enabled
                .store(false, std::sync::atomic::Ordering::Release);
            self.stop_ipc();
        }
        match revoke_err {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }

    pub fn set_mcp_enabled(&self, enabled: bool) -> Result<(), ContextError> {
        let _lc = self
            .lifecycle_lock
            .lock()
            .map_err(|_| ContextError::busy("lifecycle lock poisoned"))?;
        self.mcp_enabled
            .store(enabled, std::sync::atomic::Ordering::Release);
        if !enabled {
            let workspaces: Vec<(WorkspaceId, std::path::PathBuf)> = self
                .enabled_workspaces
                .lock()
                .map(|m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
                .unwrap_or_default();
            let mut revoke_err: Option<ContextError> = None;
            for (ws_id, db_path) in &workspaces {
                if let Err(err) = self.run_on_workspace(ws_id, db_path, 256, |store| {
                    store.revoke_all_active_grants()
                }) && revoke_err.is_none()
                {
                    revoke_err = Some(err);
                }
            }
            if let Ok(mut reg) = self.registry.lock() {
                reg.close_manual_pair_window();
                for (ws_id, _) in &workspaces {
                    reg.revoke_workspace_connections(ws_id);
                }
            }
            self.stop_ipc();
            if let Some(err) = revoke_err {
                return Err(err);
            }
        } else {
            let has_enabled = self.enabled_workspaces.lock().is_ok_and(|m| !m.is_empty());
            if has_enabled {
                self.ensure_ipc_started()?;
            }
        }
        Ok(())
    }

    pub fn active_worker_count(&self) -> usize {
        self.workers.lock().map_or(0, |w| w.len())
    }

    pub fn is_ipc_running(&self) -> bool {
        self.ipc_running.load(std::sync::atomic::Ordering::Acquire)
    }

    pub fn health_report(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
    ) -> Result<RuntimeHealthReport, ContextError> {
        let mcp_enabled = self.is_mcp_enabled();
        let ipc_running = self.is_ipc_running();
        let active_workers = self.active_worker_count();
        self.run_on_workspace(workspace_id, db_path, 256, move |store| {
            store.collect_health_metrics(mcp_enabled, ipc_running, active_workers)
        })
    }
}

fn count_query(
    conn: &rusqlite::Connection,
    sql: &str,
    workspace_id: &str,
) -> Result<usize, ContextError> {
    let n: i64 = conn
        .query_row(sql, [workspace_id], |row| row.get(0))
        .map_err(map_sqlite_error)?;
    Ok(usize::try_from(n.max(0)).unwrap_or(0))
}
