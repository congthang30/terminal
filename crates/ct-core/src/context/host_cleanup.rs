use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::context::bootstrap::PaneGrantOwnership;
use crate::context::error::ContextError;
use crate::context::host::SharedStateRuntime;
use crate::context::identity::{GrantId, WorkspaceId};

impl SharedStateRuntime {
    pub fn unregister_all_managed_panes(&self) {
        let Ok(_bind_guard) = self.binding_lock.lock() else {
            return;
        };
        let drained = self
            .registry
            .lock()
            .map(|mut reg| reg.revoke_all_managed_panes())
            .unwrap_or_default();
        if let Err(err) = self.revoke_owned_grants(&drained) {
            tracing::warn!(error = %err, "unregister all managed panes SQLite revoke failed");
        }
        self.end_managed_sessions_by_prefix(None);
    }

    pub fn pending_revocation_count(&self) -> usize {
        self.pending_revocations.lock().map_or(0, |p| p.len())
    }

    pub fn reconcile_pending_revocations(&self) -> Result<(), ContextError> {
        let _g = self
            .binding_lock
            .lock()
            .map_err(|_| ContextError::busy("binding lock poisoned"))?;
        self.revoke_owned_grants(&[])
    }

    pub(crate) fn revoke_owned_grants(
        &self,
        grants: &[PaneGrantOwnership],
    ) -> Result<(), ContextError> {
        let mut all: Vec<PaneGrantOwnership> = self
            .pending_revocations
            .lock()
            .map(|mut p| std::mem::take(&mut *p))
            .unwrap_or_default();
        for g in grants {
            if !all.iter().any(|x| x.grant_id == g.grant_id) {
                all.push(g.clone());
            }
        }
        if all.is_empty() {
            return Ok(());
        }
        let mut by_ws: BTreeMap<(WorkspaceId, PathBuf), Vec<PaneGrantOwnership>> = BTreeMap::new();
        for g in all {
            by_ws
                .entry((g.workspace_id.clone(), g.db_path.clone()))
                .or_default()
                .push(g);
        }
        let mut first_err = None;
        let mut failed = Vec::new();
        for ((ws_id, db_path), items) in by_ws {
            let ids: Vec<GrantId> = items.iter().map(|g| g.grant_id.clone()).collect();
            if let Err(err) =
                self.run_on_workspace(&ws_id, &db_path, 256, move |s| s.revoke_grants_batch(&ids))
            {
                if first_err.is_none() {
                    first_err = Some(err);
                }
                failed.extend(items);
            }
        }
        if !failed.is_empty()
            && let Ok(mut pending) = self.pending_revocations.lock()
        {
            for g in failed {
                if !pending.iter().any(|x| x.grant_id == g.grant_id) {
                    pending.push(g);
                }
            }
        }
        first_err.map_or(Ok(()), Err)
    }
}
