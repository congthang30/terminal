use crate::context::bootstrap::{BootstrapRegistry, ManualPairPending};
use crate::context::bootstrap_types::{
    BootstrapGrantPayload, ConnectionStatus, ConnectionVerificationLevel, LiveConnectionRecord,
    MANUAL_PAIR_WINDOW_TTL_MS, ManualPairFingerprint, PendingPairSummary, format_fingerprint_128,
};
use crate::context::error::ContextError;
use crate::context::identity::{
    ConnectionId, GrantId, WorkspaceId, generate_opaque_id, generate_random_bytes,
};
use crate::pty::platform_ipc::{pid_is_descendant_with_start_time, read_linux_process_start_time};

const MAX_PENDING_PAIRS: usize = 32;

impl BootstrapRegistry {
    pub fn open_manual_pair_window(&mut self) -> i64 {
        self.prune_expired();
        let until = self
            .clock
            .now_ms()
            .saturating_add(MANUAL_PAIR_WINDOW_TTL_MS);
        self.pair_window_open_until_ms = Some(until);
        until
    }

    pub fn is_pair_window_open(&self) -> bool {
        self.pair_window_open_until_ms
            .is_some_and(|u| u > self.clock.now_ms())
    }

    pub fn close_manual_pair_window(&mut self) {
        self.pair_window_open_until_ms = None;
        for item in self.manual_pairs.values_mut() {
            if !item.confirmed {
                item.revoked = true;
            }
        }
    }

    pub fn register_manual_pair(
        &mut self,
        connection_id: ConnectionId,
        peer_uid: u32,
        peer_pid: u32,
        provider_hint: Option<String>,
    ) -> Result<ManualPairFingerprint, ContextError> {
        if peer_uid != self.expected_uid {
            return Err(ContextError::denied("peer uid mismatch"));
        }
        self.prune_expired();
        let now_ms = self.clock.now_ms();
        let Some(until) = self.pair_window_open_until_ms else {
            return Err(ContextError::denied("manual pairing window is closed"));
        };
        if until <= now_ms {
            return Err(ContextError::denied("manual pairing window expired"));
        }
        if self.manual_pairs.len() >= MAX_PENDING_PAIRS {
            return Err(ContextError::busy("too many pending pairing requests"));
        }
        let matched_pane = self
            .managed_panes
            .values()
            .find(|m| {
                !m.revoked
                    && pid_is_descendant_with_start_time(peer_pid, m.shell_pid, m.shell_start_time)
            })
            .map(|m| m.pane_id.clone());
        let level = if matched_pane.is_some() {
            ConnectionVerificationLevel::PaneVerified
        } else {
            ConnectionVerificationLevel::ProcessVerified
        };
        let pair_id = generate_opaque_id("pair", 10)?;
        let fp_bytes = generate_random_bytes::<16>()?;
        let fp = ManualPairFingerprint {
            pair_id: pair_id.clone(),
            connection_id,
            fingerprint: format_fingerprint_128(&fp_bytes),
            expires_ms: until,
        };
        self.manual_pairs.insert(
            pair_id,
            ManualPairPending {
                fingerprint: fp.clone(),
                peer_pid,
                peer_start_time: read_linux_process_start_time(peer_pid),
                provider_hint,
                matched_pane_id: matched_pane,
                verification_level: level,
                approved_payload: None,
                confirmed: false,
                revoked: false,
            },
        );
        Ok(fp)
    }

    pub fn confirm_manual_pair(
        &mut self,
        pair_id: &str,
        payload: BootstrapGrantPayload,
        is_single_doc: bool,
        grant_expires_ms: i64,
    ) -> Result<LiveConnectionRecord, ContextError> {
        let now_ms = self.clock.now_ms();
        let Some(entry) = self.manual_pairs.get_mut(pair_id) else {
            return Err(ContextError::not_found("pairing session not found"));
        };
        if entry.revoked || entry.fingerprint.expires_ms <= now_ms {
            return Err(ContextError::denied("pairing session expired"));
        }
        entry.confirmed = true;
        entry.approved_payload = Some(payload.clone());
        let pane_id = entry.matched_pane_id.clone();
        let peer_pid = entry.peer_pid;
        let level = if is_single_doc {
            ConnectionVerificationLevel::SingleDocApproved
        } else if pane_id.is_some() {
            ConnectionVerificationLevel::PaneVerified
        } else {
            ConnectionVerificationLevel::ConnectionVerified
        };
        Ok(self.record_live_connection(
            &payload,
            pane_id,
            peer_pid,
            level,
            is_single_doc,
            grant_expires_ms,
        ))
    }

    pub fn reject_manual_pair(&mut self, pair_id: &str) -> bool {
        if let Some(entry) = self.manual_pairs.get_mut(pair_id) {
            entry.revoked = true;
            entry.approved_payload = None;
            return true;
        }
        false
    }

    pub fn poll_manual_pair(
        &mut self,
        pair_id: &str,
        peer_uid: u32,
        peer_pid: u32,
    ) -> Result<Option<BootstrapGrantPayload>, ContextError> {
        if peer_uid != self.expected_uid {
            return Err(ContextError::denied("peer uid mismatch"));
        }
        let now_ms = self.clock.now_ms();
        let Some(entry) = self.manual_pairs.get(pair_id) else {
            return Err(ContextError::not_found("pairing session not found"));
        };
        if entry.revoked || entry.fingerprint.expires_ms <= now_ms {
            return Err(ContextError::denied("pairing session expired"));
        }
        if entry.peer_pid != peer_pid
            || entry.peer_start_time != read_linux_process_start_time(peer_pid)
        {
            return Err(ContextError::denied(
                "pairing poll caller does not match original peer process",
            ));
        }
        if entry.confirmed {
            return Ok(entry.approved_payload.clone());
        }
        Ok(None)
    }

    pub fn list_pending_pairs(&mut self) -> Vec<PendingPairSummary> {
        self.prune_expired();
        let mut out: Vec<PendingPairSummary> = self
            .manual_pairs
            .values()
            .filter(|p| !p.revoked && !p.confirmed)
            .map(|p| PendingPairSummary {
                pair_id: p.fingerprint.pair_id.clone(),
                connection_id: p.fingerprint.connection_id.clone(),
                fingerprint: p.fingerprint.fingerprint.clone(),
                peer_pid: p.peer_pid,
                provider_hint: p.provider_hint.clone(),
                matched_pane_id: p.matched_pane_id.clone(),
                verification_level: p.verification_level,
                expires_ms: p.fingerprint.expires_ms,
                confirmed: p.confirmed,
            })
            .collect();
        out.sort_by_key(|a| a.expires_ms);
        out
    }

    pub fn list_live_connections(
        &mut self,
        workspace_id: Option<&WorkspaceId>,
    ) -> Vec<LiveConnectionRecord> {
        self.prune_expired();
        self.live_connections
            .values()
            .filter(|c| workspace_id.is_none_or(|ws| &c.workspace_id == ws))
            .cloned()
            .collect()
    }

    pub fn mark_grant_revoked(&mut self, grant_id: &GrantId) {
        for conn in self.live_connections.values_mut() {
            if conn.grant_id.as_ref() == Some(grant_id) {
                conn.status = ConnectionStatus::Revoked;
            }
        }
        for m in self.managed_panes.values_mut() {
            if m.payload.as_ref().is_some_and(|p| &p.grant_id == grant_id) {
                m.revoked = true;
                m.payload = None;
            }
        }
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
            }
        }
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

    pub(crate) fn record_live_connection(
        &mut self,
        payload: &BootstrapGrantPayload,
        pane_id: Option<String>,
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
