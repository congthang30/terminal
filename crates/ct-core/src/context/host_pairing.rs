use std::path::Path;

use crate::context::bootstrap::{BootstrapGrantPayload, LiveConnectionRecord, PendingPairSummary};
use crate::context::entry::EntryRef;
use crate::context::error::ContextError;
use crate::context::host::SharedContextHost;
use crate::context::identity::{
    AgentInstanceId, GrantId, PaneGeneration, ProviderId, ThreadId, WorkspaceId,
};
use crate::context::policy::{DEFAULT_GRANT_TTL_MS, GrantScope, SINGLE_DOC_TTL_MS};
use crate::context::store_grants::CreateGrantInput;

impl SharedContextHost {
    pub fn open_pairing_window(&self) -> Result<i64, ContextError> {
        self.ensure_ipc_started()?;
        let mut reg = self
            .registry
            .lock()
            .map_err(|_| ContextError::busy("registry lock poisoned"))?;
        Ok(reg.open_manual_pair_window())
    }

    pub fn close_pairing_window(&self) {
        if let Ok(mut reg) = self.registry.lock() {
            reg.close_manual_pair_window();
        }
    }

    pub fn is_pairing_window_open(&self) -> bool {
        self.registry
            .lock()
            .is_ok_and(|reg| reg.is_pair_window_open())
    }

    pub fn list_pending_pairs(&self) -> Vec<PendingPairSummary> {
        self.registry
            .lock()
            .map(|mut reg| reg.list_pending_pairs())
            .unwrap_or_default()
    }

    pub fn list_connections(
        &self,
        workspace_id: Option<&WorkspaceId>,
    ) -> Vec<LiveConnectionRecord> {
        self.registry
            .lock()
            .map(|mut reg| reg.list_live_connections(workspace_id))
            .unwrap_or_default()
    }

    pub fn reject_pending_pair(&self, pair_id: &str) -> bool {
        self.registry
            .lock()
            .is_ok_and(|mut reg| reg.reject_manual_pair(pair_id))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "commits SQLite grant and binds exact live MCP connection in one host call"
    )]
    pub fn approve_pending_pair(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
        thread_id: &ThreadId,
        pair_id: &str,
        single_doc_ref: Option<EntryRef>,
        author_label: String,
    ) -> Result<LiveConnectionRecord, ContextError> {
        let pending = self
            .list_pending_pairs()
            .into_iter()
            .find(|p| p.pair_id == pair_id)
            .ok_or_else(|| ContextError::not_found("pending pairing request not found"))?;
        let provider = pending
            .provider_hint
            .as_deref()
            .and_then(|raw| ProviderId::parse(raw.to_ascii_lowercase()).ok());
        let is_single_doc = single_doc_ref.is_some();
        let (scope, ttl_ms) = match single_doc_ref {
            Some(eref) => (GrantScope::single_document(eref), SINGLE_DOC_TTL_MS),
            None => (GrantScope::read_write_all(), DEFAULT_GRANT_TTL_MS),
        };
        let principal = format!(
            "{}:{}",
            provider.as_ref().map_or("agent", |p| p.as_str()),
            pending.connection_id.as_str()
        );
        let conn_id = pending.connection_id.clone();
        let tid_c = thread_id.clone();
        let principal_c = principal.clone();
        let grant = self.run_on_workspace(workspace_id, db_path, 512, move |store| {
            let inst = AgentInstanceId::generate()?;
            store.grant_access(CreateGrantInput {
                thread_id: tid_c,
                principal: principal_c,
                instance_id: inst,
                connection_id: conn_id,
                conversation_key: None,
                scope,
                ttl_ms,
            })
        })?;
        let grant_id = grant.id.clone();
        let grant_expires_ms = grant.expires_ms;
        let payload = BootstrapGrantPayload {
            workspace_id: workspace_id.clone(),
            db_path: db_path.to_path_buf(),
            thread_id: thread_id.clone(),
            grant_id: grant.id,
            principal,
            author_label,
            provider,
            connection_id: pending.connection_id,
            conversation_key: None,
            pane_generation: PaneGeneration(1),
        };
        let confirm_res = {
            let mut reg = self
                .registry
                .lock()
                .map_err(|_| ContextError::busy("registry lock poisoned"))?;
            reg.confirm_manual_pair(pair_id, payload, is_single_doc, grant_expires_ms)
        };
        if confirm_res.is_err()
            && let Err(err) = self.revoke_grant(workspace_id, db_path, &grant_id)
        {
            tracing::debug!(error = %err, "compensating grant revoke failed");
        }
        confirm_res
    }

    pub fn revoke_grant(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
        grant_id: &GrantId,
    ) -> Result<bool, ContextError> {
        let (revoked, _) = self.revoke_grant_with_panes(workspace_id, db_path, grant_id)?;
        Ok(revoked)
    }

    pub fn revoke_grant_with_panes(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
        grant_id: &GrantId,
    ) -> Result<(bool, Vec<String>), ContextError> {
        let _bind_guard = self
            .binding_lock
            .lock()
            .map_err(|_| ContextError::busy("binding lock poisoned"))?;
        let gid = grant_id.clone();
        let revoked = self.run_on_workspace(workspace_id, db_path, 256, move |store| {
            store.revoke_grant(&gid)
        })?;
        let panes = self
            .registry
            .lock()
            .map(|mut reg| reg.mark_grant_revoked(grant_id))
            .unwrap_or_default();
        Ok((revoked, panes))
    }
}
