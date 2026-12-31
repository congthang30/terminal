use crate::context::bootstrap::BootstrapRegistry;
use crate::context::bootstrap_types::{
    BootstrapGrantPayload, ConnectionStatus, ConnectionVerificationLevel, LiveConnectionRecord,
    PaneGrantOwnership,
};
use crate::context::identity::{GrantId, PaneGeneration, ThreadId, WorkspaceId};

impl BootstrapRegistry {
    pub fn mark_grant_revoked(&mut self, grant_id: &GrantId) -> Vec<String> {
        let mut affected_panes = Vec::new();
        for conn in self.live_connections.values_mut() {
            if conn.grant_id.as_ref() == Some(grant_id) {
                conn.status = ConnectionStatus::Revoked;
                if let Some(ref pid) = conn.pane_id
                    && !affected_panes.contains(pid)
                {
                    affected_panes.push(pid.clone());
                }
            }
        }
        for (pid, m) in &mut self.managed_panes {
            if m.payload.as_ref().is_some_and(|p| &p.grant_id == grant_id) {
                m.revoked = true;
                m.payload = None;
                if !affected_panes.contains(pid) {
                    affected_panes.push(pid.clone());
                }
            }
        }
        for (pid, list) in &mut self.pane_grants {
            let before = list.len();
            list.retain(|g| &g.grant_id != grant_id);
            if list.len() != before && !affected_panes.contains(pid) {
                affected_panes.push(pid.clone());
            }
        }
        self.pane_grants.retain(|_, list| !list.is_empty());
        for rec in self.records.values_mut() {
            if &rec.payload.grant_id == grant_id {
                rec.revoked = true;
            }
        }
        for pair in self.manual_pairs.values_mut() {
            if pair
                .approved_payload
                .as_ref()
                .is_some_and(|p| &p.grant_id == grant_id)
            {
                pair.revoked = true;
                pair.approved_payload = None;
            }
        }
        affected_panes
    }

    pub fn revoke_thread_connections(
        &mut self,
        workspace_id: &WorkspaceId,
        thread_id: &ThreadId,
    ) -> Vec<String> {
        let mut affected_panes = Vec::new();
        for conn in self.live_connections.values_mut() {
            if &conn.workspace_id == workspace_id && &conn.thread_id == thread_id {
                conn.status = ConnectionStatus::Revoked;
                if let Some(ref pid) = conn.pane_id
                    && !affected_panes.contains(pid)
                {
                    affected_panes.push(pid.clone());
                }
            }
        }
        for (pid, m) in &mut self.managed_panes {
            if m.payload
                .as_ref()
                .is_some_and(|p| &p.workspace_id == workspace_id && &p.thread_id == thread_id)
            {
                m.revoked = true;
                m.payload = None;
                if !affected_panes.contains(pid) {
                    affected_panes.push(pid.clone());
                }
            }
        }
        for pair in self.manual_pairs.values_mut() {
            if pair
                .approved_payload
                .as_ref()
                .is_some_and(|p| &p.workspace_id == workspace_id && &p.thread_id == thread_id)
            {
                pair.revoked = true;
                pair.approved_payload = None;
            }
        }
        affected_panes
    }

    pub fn revoke_workspace_panes_by_prefix(&mut self, prefix: &str) -> Vec<PaneGrantOwnership> {
        let pane_ids: Vec<String> = self
            .managed_panes
            .keys()
            .chain(self.pane_grants.keys())
            .filter(|k| k.starts_with(prefix))
            .cloned()
            .collect();
        let mut drained = Vec::new();
        for pid in pane_ids {
            drained.extend(self.revoke_managed_pane(&pid));
        }
        drained
    }

    pub fn revoke_all_managed_panes(&mut self) -> Vec<PaneGrantOwnership> {
        let pane_ids: Vec<String> = self
            .managed_panes
            .keys()
            .chain(self.pane_grants.keys())
            .cloned()
            .collect();
        let mut all = Vec::new();
        for pid in pane_ids {
            all.extend(self.revoke_managed_pane(&pid));
        }
        all
    }

    pub fn revoke_workspace_connections(&mut self, workspace_id: &WorkspaceId) {
        for conn in self.live_connections.values_mut() {
            if &conn.workspace_id == workspace_id {
                conn.status = ConnectionStatus::Revoked;
            }
        }
        for m in self.managed_panes.values_mut() {
            if m.payload
                .as_ref()
                .is_some_and(|p| &p.workspace_id == workspace_id)
            {
                m.revoked = true;
                m.payload = None;
            }
        }
        for list in self.pane_grants.values_mut() {
            list.retain(|g| &g.workspace_id != workspace_id);
        }
        self.pane_grants.retain(|_, list| !list.is_empty());
        for pair in self.manual_pairs.values_mut() {
            if pair
                .approved_payload
                .as_ref()
                .is_some_and(|p| &p.workspace_id == workspace_id)
            {
                pair.revoked = true;
                pair.approved_payload = None;
            }
        }
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "populates live connection record from verified bootstrap payload"
    )]
    pub(crate) fn record_live_connection(
        &mut self,
        payload: &BootstrapGrantPayload,
        pane_id: Option<String>,
        pane_generation: Option<PaneGeneration>,
        peer_pid: u32,
        verification_level: ConnectionVerificationLevel,
        is_single_doc: bool,
        expires_ms: i64,
    ) -> LiveConnectionRecord {
        let rec = LiveConnectionRecord {
            connection_id: payload.connection_id.clone(),
            grant_id: Some(payload.grant_id.clone()),
            principal: payload.principal.clone(),
            author_label: payload.author_label.clone(),
            provider: payload.provider.clone(),
            workspace_id: payload.workspace_id.clone(),
            thread_id: payload.thread_id.clone(),
            pane_id,
            pane_generation,
            peer_pid,
            verification_level,
            status: if is_single_doc {
                ConnectionStatus::Restricted
            } else {
                ConnectionStatus::Authorized
            },
            expires_ms,
        };
        self.live_connections
            .insert(payload.connection_id.clone(), rec.clone());
        rec
    }
}
