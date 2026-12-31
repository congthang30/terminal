use crate::context::bootstrap::BootstrapRegistry;
use crate::context::bootstrap_types::{
    BootstrapGrantPayload, ConnectionStatus, ManagedPaneLaunch, PaneGrantOwnership,
};
use crate::context::error::ContextError;
use crate::context::identity::PaneGeneration;
use crate::pty::platform_ipc::{pid_is_descendant_with_start_time, read_linux_process_start_time};

impl BootstrapRegistry {
    pub fn current_pane_generation(&self, pane_id: &str) -> u64 {
        self.pane_generations.get(pane_id).copied().unwrap_or(0)
    }

    pub fn list_pane_grants(&self, pane_id: &str) -> Vec<PaneGrantOwnership> {
        self.pane_grants.get(pane_id).cloned().unwrap_or_default()
    }

    pub fn register_managed_pane(
        &mut self,
        mut launch: ManagedPaneLaunch,
    ) -> (PaneGeneration, Vec<PaneGrantOwnership>) {
        let pane_id = launch.pane_id.clone();
        let next_gen = self.current_pane_generation(&pane_id).saturating_add(1);
        let gen_id = PaneGeneration(next_gen);
        self.pane_generations.insert(pane_id.clone(), next_gen);
        launch.pane_generation = gen_id;
        if let Some(ref mut p) = launch.payload {
            p.pane_generation = gen_id;
        }
        let mut replaced = self.pane_grants.remove(&pane_id).unwrap_or_default();
        if let Some(prev) = self.managed_panes.insert(pane_id.clone(), launch)
            && let Some(old_p) = prev.payload
            && !replaced.iter().any(|g| g.grant_id == old_p.grant_id)
        {
            replaced.push(PaneGrantOwnership {
                workspace_id: old_p.workspace_id,
                db_path: old_p.db_path,
                grant_id: old_p.grant_id,
                connection_id: old_p.connection_id,
                pane_generation: prev.pane_generation,
            });
        }
        for conn in self.live_connections.values_mut() {
            if conn.pane_id.as_deref() == Some(pane_id.as_str())
                && conn.pane_generation != Some(gen_id)
            {
                conn.status = ConnectionStatus::Revoked;
            }
        }
        if let Some(Some(p)) = self.managed_panes.get(&pane_id).map(|m| m.payload.as_ref()) {
            self.pane_grants.insert(
                pane_id,
                vec![PaneGrantOwnership {
                    workspace_id: p.workspace_id.clone(),
                    db_path: p.db_path.clone(),
                    grant_id: p.grant_id.clone(),
                    connection_id: p.connection_id.clone(),
                    pane_generation: gen_id,
                }],
            );
        }
        (gen_id, replaced)
    }

    pub fn revoke_managed_pane(&mut self, pane_id: &str) -> Vec<PaneGrantOwnership> {
        let next_gen = self.current_pane_generation(pane_id).saturating_add(1);
        self.pane_generations.insert(pane_id.to_string(), next_gen);
        let mut revoked = self.pane_grants.remove(pane_id).unwrap_or_default();
        if let Some(m) = self.managed_panes.get_mut(pane_id) {
            m.revoked = true;
            if let Some(old_p) = m.payload.take()
                && !revoked.iter().any(|g| g.grant_id == old_p.grant_id)
            {
                revoked.push(PaneGrantOwnership {
                    workspace_id: old_p.workspace_id,
                    db_path: old_p.db_path,
                    grant_id: old_p.grant_id,
                    connection_id: old_p.connection_id,
                    pane_generation: m.pane_generation,
                });
            }
        }
        for conn in self.live_connections.values_mut() {
            if conn.pane_id.as_deref() == Some(pane_id) {
                conn.status = ConnectionStatus::Disconnected;
            }
        }
        revoked
    }

    pub fn revoke_managed_pane_if_generation(
        &mut self,
        pane_id: &str,
        expected_gen: u64,
    ) -> Option<Vec<PaneGrantOwnership>> {
        if self.current_pane_generation(pane_id) != expected_gen {
            return None;
        }
        Some(self.revoke_managed_pane(pane_id))
    }

    pub fn try_bind_managed_descendant(
        &mut self,
        peer_uid: u32,
        peer_pid: u32,
        provider_hint: Option<&str>,
    ) -> Result<Option<BootstrapGrantPayload>, ContextError> {
        if peer_uid != self.expected_uid {
            return Err(ContextError::denied("peer uid mismatch"));
        }
        let peer_start = read_linux_process_start_time(peer_pid);
        let hint_is_agy = provider_hint.is_some_and(|h| h.eq_ignore_ascii_case("agy"));
        let matched_key = self
            .managed_panes
            .iter()
            .find(|(_, m)| {
                !m.revoked
                    && m.payload.is_some()
                    && pid_is_descendant_with_start_time(peer_pid, m.shell_pid, m.shell_start_time)
                    && match (provider_hint, m.provider.as_ref()) {
                        (Some(h), Some(p)) => p.as_str().eq_ignore_ascii_case(h),
                        _ => true,
                    }
            })
            .map(|(k, _)| k.clone());
        let Some(key) = matched_key else {
            return Ok(None);
        };
        let Some(m) = self.managed_panes.get_mut(&key) else {
            return Ok(None);
        };
        let pane_is_agy = m.provider.as_ref().is_some_and(|p| p.as_str() == "agy");
        if (pane_is_agy || hint_is_agy) && !(pane_is_agy && m.is_isolated_server) {
            return Err(ContextError::denied(
                "shared agy server requires isolated --no-server or explicit conversation proof",
            ));
        }
        // Strictly single-claim per launch generation: once claimed by (pid, start_time), no
        // other descendant may inherit the grant even after the original adapter exits.
        if let Some(prev_pid) = m.claimed_pid
            && (prev_pid != peer_pid || m.claimed_start_time != peer_start)
        {
            return Err(ContextError::denied(
                "managed pane generation already claimed by another MCP adapter",
            ));
        }
        let Some(payload) = m.payload.clone() else {
            return Ok(None);
        };
        m.claimed_pid = Some(peer_pid);
        m.claimed_start_time = peer_start;
        let pane_id = Some(m.pane_id.clone());
        let pane_gen = Some(m.pane_generation);
        let level = m.verification_level;
        let is_restricted = m.is_restricted;
        let expires_ms = m.grant_expires_ms;
        self.record_live_connection(
            &payload,
            pane_id,
            pane_gen,
            peer_pid,
            level,
            is_restricted,
            expires_ms,
        );
        Ok(Some(payload))
    }
}
