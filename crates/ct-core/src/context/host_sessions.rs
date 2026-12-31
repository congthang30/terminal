use std::path::PathBuf;

use crate::context::error::ContextError;
use crate::context::host::{ManagedSessionRecord, SharedStateRuntime};
use crate::context::identity::{SessionId, WorkspaceId};

impl SharedStateRuntime {
    pub fn track_runtime_session(
        &self,
        pane_key: String,
        workspace_id: WorkspaceId,
        db_path: PathBuf,
        session_id: SessionId,
    ) -> Result<(), ContextError> {
        let mut sessions = self
            .managed_sessions
            .lock()
            .map_err(|_| ContextError::busy("managed session map lock poisoned"))?;
        sessions.insert(
            pane_key,
            ManagedSessionRecord {
                workspace_id,
                db_path,
                session_id,
            },
        );
        Ok(())
    }

    pub fn track_managed_session(
        &self,
        pane_key: String,
        workspace_id: WorkspaceId,
        db_path: PathBuf,
        session_id: SessionId,
    ) -> Result<(), ContextError> {
        let _bind_guard = self
            .binding_lock
            .lock()
            .map_err(|_| ContextError::busy("binding lock poisoned"))?;
        let is_registered = self
            .registry
            .lock()
            .map_err(|_| ContextError::busy("registry lock poisoned"))?
            .managed_panes
            .contains_key(&pane_key);
        if !is_registered {
            return Err(ContextError::not_found(
                "managed pane is no longer registered",
            ));
        }
        let mut sessions = self
            .managed_sessions
            .lock()
            .map_err(|_| ContextError::busy("managed session map lock poisoned"))?;
        sessions.insert(
            pane_key,
            ManagedSessionRecord {
                workspace_id,
                db_path,
                session_id,
            },
        );
        Ok(())
    }

    pub(crate) fn end_managed_session(&self, pane_key: &str) {
        let record = self
            .managed_sessions
            .lock()
            .ok()
            .and_then(|mut sessions| sessions.remove(pane_key));
        if let Some(record) = record
            && let Err(error) =
                self.run_on_workspace(&record.workspace_id, &record.db_path, 128, move |store| {
                    store.end_runtime_session(&record.session_id, store.now_ms())
                })
        {
            tracing::debug!(error = %error, "runtime session close persistence failed");
        }
    }

    pub(crate) fn end_managed_sessions_by_prefix(&self, prefix: Option<&str>) {
        let records = self
            .managed_sessions
            .lock()
            .map(|mut sessions| {
                let keys = sessions
                    .keys()
                    .filter(|key| prefix.is_none_or(|prefix| key.starts_with(prefix)))
                    .cloned()
                    .collect::<Vec<_>>();
                keys.into_iter()
                    .filter_map(|key| sessions.remove(&key))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for record in records {
            if let Err(error) =
                self.run_on_workspace(&record.workspace_id, &record.db_path, 128, move |store| {
                    store.end_runtime_session(&record.session_id, store.now_ms())
                })
            {
                tracing::debug!(error = %error, "runtime session shutdown persistence failed");
            }
        }
    }
}
