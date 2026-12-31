use std::path::Path;

use crate::context::bootstrap::{
    BootstrapGrantPayload, ConnectionVerificationLevel, ManagedPaneLaunch, PaneGrantOwnership,
};
use crate::context::error::ContextError;
use crate::context::host::SharedStateRuntime;
use crate::context::identity::{
    AgentInstanceId, ConnectionId, GrantId, PaneGeneration, ProviderId, ThreadId, WorkspaceId,
};
use crate::context::policy::{AuthorizationMode, resolve_grant_policy};
use crate::context::store_grants::CreateGrantInput;
use crate::pty::platform_ipc::read_linux_process_start_time;

impl SharedStateRuntime {
    pub fn pane_generation(&self, pane_id: &str) -> u64 {
        self.registry
            .lock()
            .map_or(0, |reg| reg.current_pane_generation(pane_id))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "registers managed pane ancestry with safe read-only default when unverified"
    )]
    pub fn register_managed_pane(
        &self,
        pane_id: String,
        shell_pid: u32,
        provider: Option<ProviderId>,
        is_isolated_server: bool,
        workspace_auth: Option<(&WorkspaceId, &Path, &ThreadId, String)>,
    ) -> Result<Option<GrantId>, ContextError> {
        let (_, gid) = self.register_managed_pane_authorized(
            pane_id,
            shell_pid,
            provider,
            is_isolated_server,
            workspace_auth,
            AuthorizationMode::ReadOnly,
            None,
        )?;
        Ok(gid)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "CAS-guarded managed pane binding replacement with safe read-only default"
    )]
    pub fn register_managed_pane_cas(
        &self,
        pane_id: String,
        shell_pid: u32,
        provider: Option<ProviderId>,
        is_isolated_server: bool,
        workspace_auth: Option<(&WorkspaceId, &Path, &ThreadId, String)>,
        expected_generation: Option<u64>,
    ) -> Result<(PaneGeneration, Option<GrantId>), ContextError> {
        self.register_managed_pane_authorized(
            pane_id,
            shell_pid,
            provider,
            is_isolated_server,
            workspace_auth,
            AuthorizationMode::ReadOnly,
            expected_generation,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "CAS-guarded managed pane binding replacement enforcing explicit authorization policy"
    )]
    pub fn register_managed_pane_authorized(
        &self,
        pane_id: String,
        shell_pid: u32,
        provider: Option<ProviderId>,
        is_isolated_server: bool,
        workspace_auth: Option<(&WorkspaceId, &Path, &ThreadId, String)>,
        mode: AuthorizationMode,
        expected_generation: Option<u64>,
    ) -> Result<(PaneGeneration, Option<GrantId>), ContextError> {
        let _lc_guard = if workspace_auth.is_some() {
            Some(
                self.lifecycle_lock
                    .lock()
                    .map_err(|_| ContextError::busy("lifecycle lock poisoned"))?,
            )
        } else {
            None
        };
        let _bind_guard = self
            .binding_lock
            .lock()
            .map_err(|_| ContextError::busy("binding lock poisoned"))?;
        let (cur_gen, prior_grants) = {
            let reg = self
                .registry
                .lock()
                .map_err(|_| ContextError::busy("registry lock poisoned"))?;
            let g = reg.current_pane_generation(&pane_id);
            if let Some(exp) = expected_generation
                && g != exp
            {
                return Err(ContextError::conflict("stale pane binding generation"));
            }
            (g, reg.list_pane_grants(&pane_id))
        };

        let next_gen = PaneGeneration(cur_gen.saturating_add(1));
        let start_time = read_linux_process_start_time(shell_pid);

        let Some((ws_id, db_path, tid, author_label)) = workspace_auth else {
            let pane_key = pane_id.clone();
            let replaced = self.register_unauthenticated_pane(
                pane_id,
                next_gen,
                shell_pid,
                start_time,
                provider,
                is_isolated_server,
            )?;
            self.revoke_pane_grants(&pane_key, &replaced)?;
            return Ok((next_gen, None));
        };

        let (scope, conv_key, ttl_ms, is_restricted) =
            resolve_grant_policy(ConnectionVerificationLevel::PaneVerified, mode)?;
        let eff_level = scope.verification_level;

        if !self.is_workspace_mcp_enabled(ws_id) {
            return Err(ContextError::denied(
                "MCP adapter is disabled for this workspace",
            ));
        }
        self.ensure_ipc_started()?;
        let same_ws_ids: Vec<GrantId> = prior_grants
            .iter()
            .filter(|g| &g.workspace_id == ws_id)
            .map(|g| g.grant_id.clone())
            .collect();
        let other_ws_grants: Vec<PaneGrantOwnership> = prior_grants
            .into_iter()
            .filter(|g| &g.workspace_id != ws_id)
            .collect();

        let conn_id = ConnectionId::generate()?;
        let principal = format!(
            "{}:{pane_id}",
            provider.as_ref().map_or("agent", |p| p.as_str())
        );
        let tid_c = tid.clone();
        let principal_c = principal.clone();
        let conn_c = conn_id.clone();
        let conv_c = conv_key.clone();
        let prov_c = provider.clone();
        let label_c = author_label.clone();
        let pane_c = pane_id.clone();
        let is_single_doc = scope.single_doc_ref.is_some();
        let grant = self.run_on_workspace(ws_id, db_path, 512, move |store| {
            let inst = AgentInstanceId::generate()?;
            store.register_grant_agent_instance(
                inst.clone(),
                prov_c,
                label_c,
                pane_c,
                tid_c.clone(),
                is_single_doc,
            )?;
            store.replace_grants_and_grant_access(
                &same_ws_ids,
                CreateGrantInput {
                    thread_id: tid_c,
                    principal: principal_c,
                    instance_id: inst,
                    connection_id: conn_c,
                    conversation_key: conv_c,
                    scope,
                    ttl_ms,
                },
            )
        })?;

        let new_gid = grant.id.clone();
        let grant_expires_ms = grant.expires_ms;
        let payload = BootstrapGrantPayload {
            workspace_id: ws_id.clone(),
            db_path: db_path.to_path_buf(),
            thread_id: tid.clone(),
            grant_id: grant.id,
            principal,
            author_label,
            provider: provider.clone(),
            connection_id: conn_id,
            conversation_key: conv_key,
            pane_generation: next_gen,
        };

        let swap_res = self.registry.lock().map(|mut reg| {
            reg.register_managed_pane(ManagedPaneLaunch {
                pane_id: pane_id.clone(),
                pane_generation: next_gen,
                shell_pid,
                shell_start_time: start_time,
                provider,
                is_isolated_server,
                payload: Some(payload),
                verification_level: eff_level,
                is_restricted,
                grant_expires_ms,
                claimed_pid: None,
                claimed_start_time: None,
                revoked: false,
            })
        });
        let (assigned_gen, replaced_all) = match swap_res {
            Ok(pair) => pair,
            Err(_) => {
                self.compensate_revoke_single(ws_id, db_path, new_gid);
                return Err(ContextError::busy("registry lock poisoned"));
            }
        };

        let mut extra_to_revoke = other_ws_grants;
        for g in replaced_all {
            if &g.workspace_id != ws_id && !extra_to_revoke.iter().any(|x| x.grant_id == g.grant_id)
            {
                extra_to_revoke.push(g);
            }
        }
        if let Err(err) = self.revoke_pane_grants(&pane_id, &extra_to_revoke) {
            tracing::warn!(error = %err, "cross-workspace prior grant revoke failed; rolling back");
            self.compensate_revoke_single(ws_id, db_path, new_gid);
            if let Ok(mut reg) = self.registry.lock() {
                let _ = reg.revoke_managed_pane(&pane_id);
            }
            return Err(err);
        }
        Ok((assigned_gen, Some(new_gid)))
    }

    fn compensate_revoke_single(&self, ws_id: &WorkspaceId, db_path: &Path, gid: GrantId) {
        if let Err(err) = self.run_on_workspace(ws_id, db_path, 256, move |s| s.revoke_grant(&gid))
        {
            tracing::debug!(error = %err, "compensating grant revoke failed");
        }
    }

    fn register_unauthenticated_pane(
        &self,
        pane_id: String,
        pane_generation: PaneGeneration,
        shell_pid: u32,
        shell_start_time: Option<u64>,
        provider: Option<ProviderId>,
        is_isolated_server: bool,
    ) -> Result<Vec<PaneGrantOwnership>, ContextError> {
        let mut reg = self
            .registry
            .lock()
            .map_err(|_| ContextError::busy("registry lock poisoned"))?;
        let (_, old) = reg.register_managed_pane(ManagedPaneLaunch {
            pane_id,
            pane_generation,
            shell_pid,
            shell_start_time,
            provider,
            is_isolated_server,
            payload: None,
            verification_level: ConnectionVerificationLevel::PaneVerified,
            is_restricted: true,
            grant_expires_ms: 0,
            claimed_pid: None,
            claimed_start_time: None,
            revoked: false,
        });
        Ok(old)
    }
}
