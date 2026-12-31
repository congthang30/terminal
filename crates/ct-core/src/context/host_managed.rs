use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::context::bootstrap::{BootstrapGrantPayload, ManagedPaneLaunch, PaneGrantOwnership};
use crate::context::error::ContextError;
use crate::context::host::SharedContextHost;
use crate::context::identity::{
    AgentInstanceId, ConnectionId, GrantId, PaneGeneration, ProviderId, ThreadId, WorkspaceId,
};
use crate::context::policy::{DEFAULT_GRANT_TTL_MS, GrantScope};
use crate::context::store_grants::CreateGrantInput;
use crate::pty::platform_ipc::read_linux_process_start_time;

impl SharedContextHost {
    pub fn pane_generation(&self, pane_id: &str) -> u64 {
        self.registry
            .lock()
            .map_or(0, |reg| reg.current_pane_generation(pane_id))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "registers managed pane ancestry and replaces any prior binding atomically"
    )]
    pub fn register_managed_pane(
        &self,
        pane_id: String,
        shell_pid: u32,
        provider: Option<ProviderId>,
        is_isolated_server: bool,
        workspace_auth: Option<(&WorkspaceId, &Path, &ThreadId, String)>,
    ) -> Result<Option<GrantId>, ContextError> {
        let (_, gid) = self.register_managed_pane_cas(
            pane_id,
            shell_pid,
            provider,
            is_isolated_server,
            workspace_auth,
            None,
        )?;
        Ok(gid)
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "CAS-guarded managed pane binding replacement revoking all prior grants"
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
            let replaced = {
                let mut reg = self
                    .registry
                    .lock()
                    .map_err(|_| ContextError::busy("registry lock poisoned"))?;
                let (_, old) = reg.register_managed_pane(ManagedPaneLaunch {
                    pane_id,
                    pane_generation: next_gen,
                    shell_pid,
                    shell_start_time: start_time,
                    provider,
                    is_isolated_server,
                    payload: None,
                    grant_expires_ms: 0,
                    claimed_pid: None,
                    claimed_start_time: None,
                    revoked: false,
                });
                old
            };
            self.revoke_owned_grants(&replaced)?;
            return Ok((next_gen, None));
        };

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
        // Atomic single-TX replacement for same-workspace prior grants; rollback on failure leaves
        // prior grants and registry completely untouched.
        let grant = self.run_on_workspace(ws_id, db_path, 512, move |store| {
            let inst = AgentInstanceId::generate()?;
            store.replace_grants_and_grant_access(
                &same_ws_ids,
                CreateGrantInput {
                    thread_id: tid_c,
                    principal: principal_c,
                    instance_id: inst,
                    connection_id: conn_c,
                    conversation_key: None,
                    scope: GrantScope::read_write_all(),
                    ttl_ms: DEFAULT_GRANT_TTL_MS,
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
            conversation_key: None,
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
                grant_expires_ms,
                claimed_pid: None,
                claimed_start_time: None,
                revoked: false,
            })
        });
        let (assigned_gen, replaced_all) = match swap_res {
            Ok(pair) => pair,
            Err(_) => {
                let comp = new_gid.clone();
                if let Err(err) =
                    self.run_on_workspace(ws_id, db_path, 256, move |s| s.revoke_grant(&comp))
                {
                    tracing::debug!(error = %err, "compensating grant revoke failed");
                }
                return Err(ContextError::busy("registry lock poisoned"));
            }
        };

        // Revoke any cross-workspace prior grants and any unexpected leftover grants.
        let mut extra_to_revoke = other_ws_grants;
        for g in replaced_all {
            if &g.workspace_id != ws_id && !extra_to_revoke.iter().any(|x| x.grant_id == g.grant_id)
            {
                extra_to_revoke.push(g);
            }
        }
        if let Err(err) = self.revoke_owned_grants(&extra_to_revoke) {
            tracing::warn!(error = %err, "cross-workspace prior grant revoke failed; rolling back");
            let comp = new_gid.clone();
            if let Err(comp_err) =
                self.run_on_workspace(ws_id, db_path, 256, move |s| s.revoke_grant(&comp))
            {
                tracing::debug!(error = %comp_err, "compensating rollback revoke failed");
            }
            if let Ok(mut reg) = self.registry.lock() {
                let _ = reg.revoke_managed_pane(&pane_id);
            }
            return Err(err);
        }
        Ok((assigned_gen, Some(new_gid)))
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
        if let Err(err) = self.revoke_owned_grants(&drained) {
            tracing::debug!(error = %err, "managed pane SQLite grant revoke failed");
        }
        true
    }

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
    }

    fn revoke_owned_grants(&self, grants: &[PaneGrantOwnership]) -> Result<(), ContextError> {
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
        match first_err {
            Some(err) => Err(err),
            None => Ok(()),
        }
    }
}
