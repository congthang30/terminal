use crate::context::host::SharedStateRuntime;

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
            tracing::debug!(error = %err, "unregister all managed panes SQLite revoke failed");
        }
        self.end_managed_sessions_by_prefix(None);
    }
}
