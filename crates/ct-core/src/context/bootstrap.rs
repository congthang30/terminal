use std::collections::HashMap;

pub use crate::context::bootstrap_types::{
    BOOTSTRAP_NONCE_TTL_MS, BootstrapGrantPayload, ConnectionStatus, ConnectionVerificationLevel,
    IssueBootstrapInput, IssuedBootstrap, LiveConnectionRecord, MANUAL_PAIR_WINDOW_TTL_MS,
    ManagedPaneLaunch, ManualPairFingerprint, PendingPairSummary, TypedLaunchRecord,
    constant_time_eq, format_fingerprint_128,
};
use crate::context::digest::sha256_hex;
use crate::context::error::ContextError;
use crate::context::identity::{
    AppRunId, ConnectionId, encode_hex, generate_opaque_id, generate_random_bytes,
};
use crate::context::policy::{ContextClock, DEFAULT_GRANT_TTL_MS};
use crate::pty::platform_ipc::{pid_is_descendant_with_start_time, read_linux_process_start_time};

const MAX_BOOTSTRAP_RECORDS: usize = 128;

pub(crate) struct StoredBootstrapRecord {
    pub app_run_id: AppRunId,
    pub ancestor_pid: u32,
    pub ancestor_start_time: Option<u64>,
    pub nonce_sha256: String,
    pub payload: BootstrapGrantPayload,
    pub expires_ms: i64,
    pub consumed: bool,
    pub revoked: bool,
}

pub(crate) struct ManualPairPending {
    pub fingerprint: ManualPairFingerprint,
    pub peer_pid: u32,
    pub peer_start_time: Option<u64>,
    pub provider_hint: Option<String>,
    pub matched_pane_id: Option<String>,
    pub verification_level: ConnectionVerificationLevel,
    pub approved_payload: Option<BootstrapGrantPayload>,
    pub confirmed: bool,
    pub revoked: bool,
}

pub struct BootstrapRegistry {
    pub(crate) clock: ContextClock,
    pub(crate) expected_uid: u32,
    pub(crate) records: HashMap<String, StoredBootstrapRecord>,
    pub(crate) pair_window_open_until_ms: Option<i64>,
    pub(crate) manual_pairs: HashMap<String, ManualPairPending>,
    pub(crate) managed_panes: HashMap<String, ManagedPaneLaunch>,
    pub(crate) live_connections: HashMap<ConnectionId, LiveConnectionRecord>,
}

impl BootstrapRegistry {
    pub fn new(clock: ContextClock, expected_uid: u32) -> Self {
        Self {
            clock,
            expected_uid,
            records: HashMap::new(),
            pair_window_open_until_ms: None,
            manual_pairs: HashMap::new(),
            managed_panes: HashMap::new(),
            live_connections: HashMap::new(),
        }
    }

    pub fn prune_expired(&mut self) {
        let now_ms = self.clock.now_ms();
        self.records
            .retain(|_, r| !r.revoked && r.expires_ms > now_ms && !r.consumed);
        self.manual_pairs
            .retain(|_, p| !p.revoked && p.fingerprint.expires_ms > now_ms);
        for conn in self.live_connections.values_mut() {
            if matches!(
                conn.status,
                ConnectionStatus::Authorized | ConnectionStatus::Restricted
            ) && conn.expires_ms <= now_ms
            {
                conn.status = ConnectionStatus::Expired;
            }
        }
    }

    pub fn issue(&mut self, input: IssueBootstrapInput) -> Result<IssuedBootstrap, ContextError> {
        self.prune_expired();
        if self.records.len() >= MAX_BOOTSTRAP_RECORDS {
            return Err(ContextError::busy("too many pending bootstrap launches"));
        }
        let launch_id = generate_opaque_id("lch", 12)?;
        let raw_nonce = generate_random_bytes::<32>()?;
        let nonce_hex = encode_hex(&raw_nonce);
        let nonce_sha256 = sha256_hex(nonce_hex.as_bytes());
        let expires_ms = self.clock.now_ms().saturating_add(BOOTSTRAP_NONCE_TTL_MS);
        let ancestor_start_time = read_linux_process_start_time(input.ancestor_pid);
        self.records.insert(
            launch_id.clone(),
            StoredBootstrapRecord {
                app_run_id: input.app_run_id,
                ancestor_pid: input.ancestor_pid,
                ancestor_start_time,
                nonce_sha256,
                payload: input.payload,
                expires_ms,
                consumed: false,
                revoked: false,
            },
        );
        Ok(IssuedBootstrap {
            launch_id,
            nonce_hex,
            expires_ms,
        })
    }

    pub fn revoke_launch(&mut self, launch_id: &str) -> bool {
        if let Some(rec) = self.records.get_mut(launch_id) {
            rec.revoked = true;
            return true;
        }
        false
    }

    pub fn redeem(
        &mut self,
        app_run_id: &AppRunId,
        launch_id: &str,
        nonce_hex: &str,
        peer_uid: u32,
        peer_pid: u32,
    ) -> Result<BootstrapGrantPayload, ContextError> {
        if peer_uid != self.expected_uid {
            return Err(ContextError::denied("peer uid mismatch"));
        }
        let now_ms = self.clock.now_ms();
        let Some(rec) = self.records.get_mut(launch_id) else {
            return Err(ContextError::denied("unknown launch id"));
        };
        if rec.revoked || rec.consumed || rec.expires_ms <= now_ms {
            return Err(ContextError::denied(
                "bootstrap capability expired or consumed",
            ));
        }
        if &rec.app_run_id != app_run_id {
            return Err(ContextError::denied("app run id mismatch"));
        }
        if !pid_is_descendant_with_start_time(peer_pid, rec.ancestor_pid, rec.ancestor_start_time) {
            return Err(ContextError::denied(
                "peer process ancestry verification failed",
            ));
        }
        let candidate_hash = sha256_hex(nonce_hex.as_bytes());
        if !constant_time_eq(candidate_hash.as_bytes(), rec.nonce_sha256.as_bytes()) {
            rec.revoked = true;
            return Err(ContextError::denied("invalid bootstrap proof"));
        }
        rec.consumed = true;
        let payload = rec.payload.clone();
        let expires_ms = self.clock.now_ms().saturating_add(DEFAULT_GRANT_TTL_MS);
        self.record_live_connection(
            &payload,
            None,
            peer_pid,
            ConnectionVerificationLevel::PaneVerified,
            false,
            expires_ms,
        );
        Ok(payload)
    }

    pub fn register_managed_pane(&mut self, launch: ManagedPaneLaunch) {
        self.managed_panes.insert(launch.pane_id.clone(), launch);
    }

    pub fn revoke_managed_pane(&mut self, pane_id: &str) -> Option<BootstrapGrantPayload> {
        let payload = if let Some(m) = self.managed_panes.get_mut(pane_id) {
            m.revoked = true;
            m.payload.take()
        } else {
            None
        };
        for conn in self.live_connections.values_mut() {
            if conn.pane_id.as_deref() == Some(pane_id) {
                conn.status = ConnectionStatus::Disconnected;
            }
        }
        payload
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
        if let Some(prev_pid) = m.claimed_pid
            && prev_pid != peer_pid
            && read_linux_process_start_time(prev_pid).is_some()
        {
            return Err(ContextError::denied(
                "managed pane already bound to an active MCP adapter",
            ));
        }
        let Some(payload) = m.payload.clone() else {
            return Ok(None);
        };
        m.claimed_pid = Some(peer_pid);
        let pane_id = Some(m.pane_id.clone());
        let expires_ms = m.grant_expires_ms;
        self.record_live_connection(
            &payload,
            pane_id,
            peer_pid,
            ConnectionVerificationLevel::PaneVerified,
            false,
            expires_ms,
        );
        Ok(Some(payload))
    }
}
