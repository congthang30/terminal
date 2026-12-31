use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::context::bootstrap::{
    BootstrapGrantPayload, ConnectionVerificationLevel, LiveConnectionRecord, PaneGrantOwnership,
    PendingPairSummary,
};
use crate::context::entry::EntryRef;
use crate::context::error::ContextError;
use crate::context::host::SharedStateRuntime;
use crate::context::identity::{
    AgentInstanceId, GrantId, PaneGeneration, ProviderId, ThreadId, WorkspaceId,
};
use crate::context::policy::{AuthorizationMode, resolve_grant_policy};
use crate::context::store_grants::CreateGrantInput;

impl SharedStateRuntime {
    pub fn open_pairing_window(&self) -> Result<i64, ContextError> {
        let _lc = self
            .lifecycle_lock
            .lock()
            .map_err(|_| ContextError::busy("lifecycle lock poisoned"))?;
        if !self.is_mcp_enabled() {
            return Err(ContextError::denied("MCP adapter is disabled"));
        }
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
        self.registry.lock().is_ok_and(|r| r.is_pair_window_open())
    }

    pub fn list_pending_pairs(&self) -> Vec<PendingPairSummary> {
        self.registry
            .lock()
            .map(|mut r| r.list_pending_pairs())
            .unwrap_or_default()
    }

    pub fn list_connections(
        &self,
        workspace_id: Option<&WorkspaceId>,
    ) -> Vec<LiveConnectionRecord> {
        self.registry
            .lock()
            .map(|mut r| r.list_live_connections(workspace_id))
            .unwrap_or_default()
    }

    pub fn reject_pending_pair(&self, pair_id: &str) -> bool {
        self.registry
            .lock()
            .is_ok_and(|mut r| r.reject_manual_pair(pair_id))
    }

    pub fn approve_pending_pair(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
        thread_id: &ThreadId,
        pair_id: &str,
        single_doc_ref: Option<EntryRef>,
        author_label: String,
    ) -> Result<LiveConnectionRecord, ContextError> {
        let mode = single_doc_ref.map_or(
            AuthorizationMode::ReadOnly,
            AuthorizationMode::SingleDocument,
        );
        self.approve_pending_pair_with_policy(
            workspace_id,
            db_path,
            thread_id,
            pair_id,
            mode,
            None,
            author_label,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "commits policy-checked SQLite grant with explicit provider attribution"
    )]
    pub fn approve_pending_pair_with_policy(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
        thread_id: &ThreadId,
        pair_id: &str,
        mode: AuthorizationMode,
        confirmed_provider: Option<ProviderId>,
        author_label: String,
    ) -> Result<LiveConnectionRecord, ContextError> {
        let _lc = self
            .lifecycle_lock
            .lock()
            .map_err(|_| ContextError::busy("lifecycle lock poisoned"))?;
        if !self.is_workspace_mcp_enabled(workspace_id) {
            return Err(ContextError::denied("MCP disabled for workspace"));
        }
        let pending = self
            .list_pending_pairs()
            .into_iter()
            .find(|p| p.pair_id == pair_id)
            .ok_or_else(|| ContextError::not_found("pending pairing request not found"))?;
        let provider = confirmed_provider.or_else(|| {
            pending
                .provider_hint
                .as_deref()
                .and_then(|raw| ProviderId::parse(raw.to_ascii_lowercase()).ok())
        });
        let base_level = if pending.matched_pane_id.is_some() {
            ConnectionVerificationLevel::PaneVerified
        } else {
            ConnectionVerificationLevel::ConnectionVerified
        };
        let (scope, conv_key, ttl_ms, is_restricted) = resolve_grant_policy(base_level, mode)?;
        let eff_level = scope.verification_level;
        let is_single_doc = scope.single_doc_ref.is_some();
        let principal = format!(
            "{}:{}",
            provider.as_ref().map_or("agent", |p| p.as_str()),
            pending.connection_id.as_str()
        );
        let conn_id = pending.connection_id.clone();
        let (tid_c, principal_c, conv_c, prov_c, label_c) = (
            thread_id.clone(),
            principal.clone(),
            conv_key.clone(),
            provider.clone(),
            author_label.clone(),
        );
        let grant = self.run_on_workspace(workspace_id, db_path, 512, move |store| {
            let inst = AgentInstanceId::generate()?;
            store.register_grant_agent_instance(
                inst.clone(),
                prov_c,
                label_c,
                conn_id.as_str().to_string(),
                tid_c.clone(),
                is_single_doc,
            )?;
            store.grant_access(CreateGrantInput {
                thread_id: tid_c,
                principal: principal_c,
                instance_id: inst,
                connection_id: conn_id,
                conversation_key: conv_c,
                scope,
                ttl_ms,
            })
        })?;
        let (grant_id, grant_expires_ms) = (grant.id.clone(), grant.expires_ms);
        let payload = BootstrapGrantPayload {
            workspace_id: workspace_id.clone(),
            db_path: db_path.to_path_buf(),
            thread_id: thread_id.clone(),
            grant_id: grant.id,
            principal,
            author_label,
            provider,
            connection_id: pending.connection_id,
            conversation_key: conv_key,
            pane_generation: PaneGeneration(1),
        };
        let confirm_res = self
            .registry
            .lock()
            .map_err(|_| ContextError::busy("registry lock poisoned"))?
            .confirm_manual_pair(pair_id, payload, eff_level, is_restricted, grant_expires_ms);
        if confirm_res.is_err()
            && let Err(err) = self.revoke_grant(workspace_id, db_path, &grant_id)
        {
            tracing::debug!(error = %err, "compensating grant revoke failed");
        }
        confirm_res
    }

    pub fn revoke_grant(
        &self,
        ws: &WorkspaceId,
        db: &Path,
        gid: &GrantId,
    ) -> Result<bool, ContextError> {
        Ok(self.revoke_grant_with_panes(ws, db, gid)?.0)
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
        let revoked =
            self.run_on_workspace(workspace_id, db_path, 256, move |s| s.revoke_grant(&gid))?;
        let panes = self
            .registry
            .lock()
            .map(|mut r| r.mark_grant_revoked(grant_id))
            .unwrap_or_default();
        Ok((revoked, panes))
    }

    pub fn unregister_managed_pane(&self, pane_id: &str) {
        let _ = self.unregister_managed_pane_cas(pane_id, None);
    }

    pub fn unregister_managed_pane_cas(
        &self,
        pane_id: &str,
        expected_generation: Option<u64>,
    ) -> bool {
        let Ok(_bind_guard) = self.binding_lock.lock() else {
            return false;
        };
        let drained = {
            let Ok(mut reg) = self.registry.lock() else {
                return false;
            };
            match expected_generation {
                Some(exp) => match reg.revoke_managed_pane_if_generation(pane_id, exp) {
                    Some(list) => list,
                    None => return false,
                },
                None => reg.revoke_managed_pane(pane_id),
            }
        };
        let revoke_ok = match self.revoke_owned_grants(&drained) {
            Ok(()) => true,
            Err(err) => {
                tracing::warn!(error = %err, "managed pane SQLite grant revoke failed");
                false
            }
        };
        self.end_managed_session(pane_id);
        revoke_ok
    }

    pub fn revoke_thread_connections(&self, ws: &WorkspaceId, tid: &ThreadId) -> Vec<String> {
        self.registry
            .lock()
            .map(|mut r| r.revoke_thread_connections(ws, tid))
            .unwrap_or_default()
    }

    pub fn unregister_workspace_panes(&self, workspace_prefix: &str) {
        let Ok(_bind_guard) = self.binding_lock.lock() else {
            return;
        };
        let drained = self
            .registry
            .lock()
            .map(|mut r| r.revoke_workspace_panes_by_prefix(workspace_prefix))
            .unwrap_or_default();
        if let Err(err) = self.revoke_owned_grants(&drained) {
            tracing::warn!(error = %err, "workspace panes SQLite grant revoke failed");
        }
        self.end_managed_sessions_by_prefix(Some(workspace_prefix));
    }

    pub(crate) fn revoke_owned_grants(
        &self,
        grants: &[PaneGrantOwnership],
    ) -> Result<(), ContextError> {
        let mut by_ws: BTreeMap<(WorkspaceId, PathBuf), Vec<GrantId>> = BTreeMap::new();
        for g in grants {
            by_ws
                .entry((g.workspace_id.clone(), g.db_path.clone()))
                .or_default()
                .push(g.grant_id.clone());
        }
        let mut first_err = None;
        for ((ws_id, db_path), ids) in by_ws {
            if let Err(err) =
                self.run_on_workspace(&ws_id, &db_path, 256, move |s| s.revoke_grants_batch(&ids))
                && first_err.is_none()
            {
                first_err = Some(err);
            }
        }
        first_err.map_or(Ok(()), Err)
    }
}
