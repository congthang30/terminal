use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::context::bootstrap::PaneGrantOwnership;
use crate::context::error::ContextError;
use crate::context::host::{PendingGrantRevocation, SharedStateRuntime};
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
        let pending = self
            .pending_revocations
            .lock()
            .map(|mut p| std::mem::take(&mut *p))
            .unwrap_or_default();
        self.execute_revocations(pending)
    }

    /// Operation-specific revocation: only revokes `grants` belonging to the current
    /// operation, never pulling unrelated workspaces' pending revocations.
    pub(crate) fn revoke_owned_grants(
        &self,
        grants: &[PaneGrantOwnership],
    ) -> Result<(), ContextError> {
        let items = grants
            .iter()
            .cloned()
            .map(|ownership| PendingGrantRevocation {
                pane_id: None,
                ownership,
            })
            .collect();
        self.execute_revocations(items)
    }

    /// Pane-scoped revocation: revokes `grants` plus any pending revocations recorded
    /// for this exact `pane_id`, without touching any other pane or workspace.
    pub(crate) fn revoke_pane_grants(
        &self,
        pane_id: &str,
        grants: &[PaneGrantOwnership],
    ) -> Result<(), ContextError> {
        let mut items = self.take_pending_matching(|p| p.pane_id.as_deref() == Some(pane_id));
        for g in grants {
            if !items.iter().any(|x| x.ownership.grant_id == g.grant_id) {
                items.push(PendingGrantRevocation {
                    pane_id: Some(pane_id.to_string()),
                    ownership: g.clone(),
                });
            }
        }
        self.execute_revocations(items)
    }

    /// Workspace-prefix-scoped revocation: revokes `grants` plus any pending revocations
    /// whose `pane_id` starts with `workspace_prefix`, without touching other workspaces.
    pub(crate) fn revoke_workspace_prefix_grants(
        &self,
        workspace_prefix: &str,
        grants: &[PaneGrantOwnership],
    ) -> Result<(), ContextError> {
        let mut items = self.take_pending_matching(|p| {
            p.pane_id
                .as_deref()
                .is_some_and(|id| id.starts_with(workspace_prefix))
        });
        for g in grants {
            if !items.iter().any(|x| x.ownership.grant_id == g.grant_id) {
                items.push(PendingGrantRevocation {
                    pane_id: Some(workspace_prefix.to_string()),
                    ownership: g.clone(),
                });
            }
        }
        self.execute_revocations(items)
    }

    fn take_pending_matching<F>(&self, pred: F) -> Vec<PendingGrantRevocation>
    where
        F: Fn(&PendingGrantRevocation) -> bool,
    {
        let Ok(mut pending) = self.pending_revocations.lock() else {
            return Vec::new();
        };
        let mut matched = Vec::new();
        let mut keep = Vec::new();
        for item in std::mem::take(&mut *pending) {
            if pred(&item) {
                matched.push(item);
            } else {
                keep.push(item);
            }
        }
        *pending = keep;
        matched
    }

    fn execute_revocations(&self, items: Vec<PendingGrantRevocation>) -> Result<(), ContextError> {
        if items.is_empty() {
            return Ok(());
        }
        let mut by_ws: BTreeMap<(WorkspaceId, PathBuf), Vec<PendingGrantRevocation>> =
            BTreeMap::new();
        for item in items {
            by_ws
                .entry((
                    item.ownership.workspace_id.clone(),
                    item.ownership.db_path.clone(),
                ))
                .or_default()
                .push(item);
        }
        let mut first_err = None;
        let mut failed = Vec::new();
        for ((ws_id, db_path), group) in by_ws {
            let ids: Vec<GrantId> = group.iter().map(|g| g.ownership.grant_id.clone()).collect();
            if let Err(err) =
                self.run_on_workspace(&ws_id, &db_path, 256, move |s| s.revoke_grants_batch(&ids))
            {
                if first_err.is_none() {
                    first_err = Some(err);
                }
                failed.extend(group);
            }
        }
        if !failed.is_empty()
            && let Ok(mut pending) = self.pending_revocations.lock()
        {
            for item in failed {
                if !pending
                    .iter()
                    .any(|x| x.ownership.grant_id == item.ownership.grant_id)
                {
                    pending.push(item);
                }
            }
        }
        first_err.map_or(Ok(()), Err)
    }
}
