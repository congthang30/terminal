use std::collections::HashMap;
use std::path::Path;

use crate::context::error::ContextError;
use crate::context::host::{ManagedWorkerEntry, SharedStateRuntime};
use crate::context::identity::{ContextSessionId, WorkspaceId};
use crate::context::policy::ContextClock;
use crate::context::session_catalog::{
    CATALOG_DB_FILENAME, ContextSessionLifecycle, SessionCleanupReport, WorkspaceSessionCatalog,
    workspace_dir_from_db_path,
};
use crate::context::session_catalog_cleanup::is_session_expired;
use crate::context::session_catalog_leases::SessionLeaseGuard;

pub(crate) fn acquire_app_worker_lease(
    workspace_id: &WorkspaceId,
    session_id: &ContextSessionId,
    db_path: &Path,
) -> Result<Option<SessionLeaseGuard>, ContextError> {
    let Some(ws_dir) = workspace_dir_from_db_path(db_path) else {
        return Ok(None);
    };
    if !ws_dir.join(CATALOG_DB_FILENAME).is_file() {
        return Ok(None);
    }
    let mut catalog =
        WorkspaceSessionCatalog::open(&ws_dir, workspace_id.clone(), ContextClock::System)?;
    let now_ms = catalog.now_ms();
    let holder_key = format!("worker:{}:{}", workspace_id.as_str(), session_id.as_str());
    let lease = catalog.acquire_lease(
        session_id,
        "app_worker",
        std::process::id(),
        &holder_key,
        now_ms,
    )?;
    Ok(Some(lease))
}

impl SharedStateRuntime {
    pub fn in_use_session_counts(
        &self,
        workspace_dir: &Path,
        workspace_id: &WorkspaceId,
        clock: ContextClock,
    ) -> Result<HashMap<ContextSessionId, usize>, ContextError> {
        let mut catalog =
            WorkspaceSessionCatalog::open(workspace_dir, workspace_id.clone(), clock)?;
        let now_ms = catalog.now_ms();
        let mut counts = HashMap::new();
        if let Ok(sessions) = self.managed_sessions.lock() {
            for rec in sessions.values() {
                if &rec.workspace_id == workspace_id {
                    *counts.entry(rec.context_session_id.clone()).or_insert(0) += 1;
                }
            }
        }
        if let Err(err) = catalog.active_lease_counts(now_ms) {
            tracing::debug!(error = %err, "lease prune skipped while counting in-use sessions");
        }
        // Merge external/cross-process leases (excluding our own idle app_worker leases).
        if let Ok(mut stmt) = catalog.conn.prepare(
            "SELECT session_id, COUNT(*) FROM session_lease
             WHERE holder_kind != 'app_worker' AND holder_kind != 'pane'
             GROUP BY session_id",
        ) && let Ok(rows) =
            stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
        {
            for item in rows.flatten() {
                if let Ok(sid) = ContextSessionId::parse(item.0) {
                    *counts.entry(sid).or_insert(0) += item.1.max(0) as usize;
                }
            }
        }
        Ok(counts)
    }

    pub fn delete_context_session(
        &self,
        workspace_dir: &Path,
        workspace_id: &WorkspaceId,
        session_id: &ContextSessionId,
        allow_early: bool,
        auto_clean_days: u32,
        clock: ContextClock,
    ) -> Result<(), ContextError> {
        if self.has_active_pane_for_session(workspace_id, session_id) {
            return Err(ContextError::busy(
                "cannot delete context session currently used by an open pane",
            ));
        }
        // Drop any idle cached worker so SQLite file handles and its app_worker lease release first.
        self.stop_workspace_session_worker(workspace_id, session_id);
        let mut catalog =
            WorkspaceSessionCatalog::open(workspace_dir, workspace_id.clone(), clock)?;
        let now_ms = catalog.now_ms();
        catalog.delete_session_now(session_id, allow_early, auto_clean_days, now_ms)
    }

    pub fn clean_expired_context_sessions(
        &self,
        workspace_dir: &Path,
        workspace_id: &WorkspaceId,
        auto_clean_days: u32,
        clock: ContextClock,
    ) -> Result<SessionCleanupReport, ContextError> {
        let mut catalog =
            WorkspaceSessionCatalog::open(workspace_dir, workspace_id.clone(), clock)?;
        let now_ms = catalog.now_ms();
        let sessions = catalog.list_sessions()?;
        for rec in &sessions {
            let needs_retry = rec.lifecycle != ContextSessionLifecycle::Active;
            let expired = !rec.is_selected
                && !rec.is_pinned
                && is_session_expired(rec, auto_clean_days, now_ms);
            if (needs_retry || expired)
                && !self.has_active_pane_for_session(workspace_id, &rec.session_id)
            {
                self.stop_workspace_session_worker(workspace_id, &rec.session_id);
            }
        }
        catalog.clean_expired_sessions(auto_clean_days, now_ms)
    }

    pub fn disable_workspace(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
    ) -> Result<i64, ContextError> {
        let _lc = self
            .lifecycle_lock
            .lock()
            .map_err(|_| ContextError::busy("lifecycle lock poisoned"))?;
        let ws = self.run_on_workspace(workspace_id, db_path, 256, |store| {
            store.set_workspace_enabled(false)
        })?;
        if let Ok(mut reg) = self.registry.lock() {
            reg.revoke_workspace_connections(workspace_id);
        }
        if let Ok(mut map) = self.enabled_workspaces.lock() {
            map.remove(workspace_id);
        }
        self.stop_workspace_worker(workspace_id);
        let should_stop_ipc = self.enabled_workspaces.lock().is_ok_and(|m| m.is_empty());
        if should_stop_ipc {
            self.stop_ipc();
        }
        Ok(ws.current_revision)
    }

    pub fn stop_workspace_session_worker(
        &self,
        workspace_id: &WorkspaceId,
        session_id: &ContextSessionId,
    ) {
        let dropped = self
            .workers
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(&(workspace_id.clone(), session_id.clone())));
        drop(dropped);
    }

    pub fn stop_workspace_worker(&self, workspace_id: &WorkspaceId) {
        let dropped: Vec<ManagedWorkerEntry> = self
            .workers
            .lock()
            .map(|mut guard| {
                let keys: Vec<(WorkspaceId, ContextSessionId)> = guard
                    .keys()
                    .filter(|(ws, _)| ws == workspace_id)
                    .cloned()
                    .collect();
                keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
            })
            .unwrap_or_default();
        drop(dropped);
    }

    pub fn has_active_pane_for_session(
        &self,
        workspace_id: &WorkspaceId,
        session_id: &ContextSessionId,
    ) -> bool {
        self.managed_sessions.lock().is_ok_and(|sessions| {
            sessions
                .values()
                .any(|r| &r.workspace_id == workspace_id && &r.context_session_id == session_id)
        })
    }
}
