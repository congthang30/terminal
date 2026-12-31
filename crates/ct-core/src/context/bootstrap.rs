use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::context::digest::sha256_hex;
use crate::context::error::ContextError;
use crate::context::identity::{
    AgentInstanceId, AppRunId, ConnectionId, ConversationKey, GrantId, PaneGeneration, ProviderId,
    ThreadId, WorkspaceId, encode_hex, generate_opaque_id, generate_random_bytes,
};
use crate::context::policy::{ContextClock, GrantScope};

pub const BOOTSTRAP_NONCE_TTL_MS: i64 = 60 * 1000;
pub const MANUAL_PAIR_WINDOW_TTL_MS: i64 = 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BootstrapGrantPayload {
    pub workspace_id: WorkspaceId,
    pub db_path: PathBuf,
    pub thread_id: ThreadId,
    pub grant_id: GrantId,
    pub principal: String,
    pub author_label: String,
    pub provider: Option<ProviderId>,
    pub connection_id: ConnectionId,
    pub conversation_key: Option<ConversationKey>,
    pub pane_generation: PaneGeneration,
}

#[derive(Debug, Clone)]
pub struct IssueBootstrapInput {
    pub app_run_id: AppRunId,
    pub ancestor_pid: u32,
    pub payload: BootstrapGrantPayload,
}

#[derive(Debug, Clone)]
pub struct IssuedBootstrap {
    pub launch_id: String,
    pub nonce_hex: String,
    pub expires_ms: i64,
}

struct StoredBootstrapRecord {
    app_run_id: AppRunId,
    ancestor_pid: u32,
    nonce_sha256: String,
    payload: BootstrapGrantPayload,
    expires_ms: i64,
    consumed: bool,
    revoked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualPairFingerprint {
    pub pair_id: String,
    pub connection_id: ConnectionId,
    pub fingerprint: String,
    pub expires_ms: i64,
}

struct ManualPairPending {
    fingerprint: ManualPairFingerprint,
    approved_payload: Option<BootstrapGrantPayload>,
    confirmed: bool,
    revoked: bool,
}

pub struct BootstrapRegistry {
    clock: ContextClock,
    expected_uid: u32,
    records: HashMap<String, StoredBootstrapRecord>,
    pair_window_open_until_ms: Option<i64>,
    manual_pairs: HashMap<String, ManualPairPending>,
}

impl BootstrapRegistry {
    pub fn new(clock: ContextClock, expected_uid: u32) -> Self {
        Self {
            clock,
            expected_uid,
            records: HashMap::new(),
            pair_window_open_until_ms: None,
            manual_pairs: HashMap::new(),
        }
    }

    pub fn issue(&mut self, input: IssueBootstrapInput) -> Result<IssuedBootstrap, ContextError> {
        let launch_id = generate_opaque_id("lch", 12)?;
        let raw_nonce = generate_random_bytes::<32>()?;
        let nonce_hex = encode_hex(&raw_nonce);
        let nonce_sha256 = sha256_hex(nonce_hex.as_bytes());
        let expires_ms = self.clock.now_ms().saturating_add(BOOTSTRAP_NONCE_TTL_MS);
        self.records.insert(
            launch_id.clone(),
            StoredBootstrapRecord {
                app_run_id: input.app_run_id,
                ancestor_pid: input.ancestor_pid,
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
        if !crate::pty::platform_ipc::pid_is_descendant_of(peer_pid, rec.ancestor_pid) {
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
        Ok(rec.payload.clone())
    }

    pub fn open_manual_pair_window(&mut self) -> i64 {
        let until = self
            .clock
            .now_ms()
            .saturating_add(MANUAL_PAIR_WINDOW_TTL_MS);
        self.pair_window_open_until_ms = Some(until);
        until
    }

    pub fn close_manual_pair_window(&mut self) {
        self.pair_window_open_until_ms = None;
        for item in self.manual_pairs.values_mut() {
            item.revoked = true;
        }
    }

    pub fn register_manual_pair(
        &mut self,
        connection_id: ConnectionId,
        peer_uid: u32,
    ) -> Result<ManualPairFingerprint, ContextError> {
        if peer_uid != self.expected_uid {
            return Err(ContextError::denied("peer uid mismatch"));
        }
        let now_ms = self.clock.now_ms();
        let Some(until) = self.pair_window_open_until_ms else {
            return Err(ContextError::denied("manual pairing window is closed"));
        };
        if until <= now_ms {
            return Err(ContextError::denied("manual pairing window expired"));
        }
        let pair_id = generate_opaque_id("pair", 10)?;
        let fp_bytes = generate_random_bytes::<16>()?;
        let fingerprint = format_fingerprint_128(&fp_bytes);
        let fp = ManualPairFingerprint {
            pair_id: pair_id.clone(),
            connection_id,
            fingerprint,
            expires_ms: until,
        };
        self.manual_pairs.insert(
            pair_id,
            ManualPairPending {
                fingerprint: fp.clone(),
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
    ) -> Result<(), ContextError> {
        let now_ms = self.clock.now_ms();
        let Some(entry) = self.manual_pairs.get_mut(pair_id) else {
            return Err(ContextError::not_found("pairing session not found"));
        };
        if entry.revoked || entry.fingerprint.expires_ms <= now_ms {
            return Err(ContextError::denied("pairing session expired"));
        }
        entry.confirmed = true;
        entry.approved_payload = Some(payload);
        Ok(())
    }

    pub fn poll_manual_pair(
        &mut self,
        pair_id: &str,
        peer_uid: u32,
    ) -> Result<Option<BootstrapGrantPayload>, ContextError> {
        if peer_uid != self.expected_uid {
            return Err(ContextError::denied("peer uid mismatch"));
        }
        let now_ms = self.clock.now_ms();
        let Some(entry) = self.manual_pairs.get_mut(pair_id) else {
            return Err(ContextError::not_found("pairing session not found"));
        };
        if entry.revoked || entry.fingerprint.expires_ms <= now_ms {
            return Err(ContextError::denied("pairing session expired"));
        }
        if entry.confirmed {
            return Ok(entry.approved_payload.take());
        }
        Ok(None)
    }
}

pub fn format_fingerprint_128(bytes: &[u8; 16]) -> String {
    let hex = encode_hex(bytes).to_ascii_uppercase();
    format!(
        "{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..16],
        &hex[16..24],
        &hex[24..32]
    )
}

pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

#[derive(Debug, Clone)]
pub struct TypedLaunchRecord {
    pub app_run_id: AppRunId,
    pub workspace_id: WorkspaceId,
    pub thread_id: ThreadId,
    pub instance_id: AgentInstanceId,
    pub pane_generation: PaneGeneration,
    pub executable_path: PathBuf,
    pub scope: GrantScope,
}
