use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::digest::{generate_fingerprint_128, generate_nonce_hex, sha256_hex};
use crate::oracle_proto::IssueBootstrapSpec;
use crate::pairing_os::{create_private_dir, current_uid, is_descendant_of, peer_credentials};
use crate::types::{
    ConnectionGrant, ContextKind, ContractError, ErrorCode, ProofLevel, SpikeClock,
};

#[derive(Debug, Clone)]
pub struct ManualPairingSession {
    pub public_fingerprint: String,
    pub opened_ms: u64,
    pub expires_ms: u64,
    pub closed: bool,
}

impl ManualPairingSession {
    pub fn open(now_ms: u64, ttl_ms: u64) -> Result<Self, std::io::Error> {
        Ok(Self {
            public_fingerprint: generate_fingerprint_128()?,
            opened_ms: now_ms,
            expires_ms: now_ms.saturating_add(ttl_ms),
            closed: false,
        })
    }

    pub fn is_open(&self, now_ms: u64) -> bool {
        !self.closed && now_ms <= self.expires_ms
    }

    pub fn close(&mut self) {
        self.closed = true;
    }

    pub fn verify_user_confirm(&self, shown_fingerprint: &str, now_ms: u64) -> bool {
        self.is_open(now_ms) && self.public_fingerprint == shown_fingerprint
    }
}

#[derive(Debug, Clone)]
pub struct LaunchBootstrapRecord {
    pub nonce_hash: String,
    pub app_run_id: String,
    pub workspace_id: String,
    pub thread_id: String,
    pub launch_id: String,
    pub principal: String,
    pub author_label: String,
    pub provider: Option<String>,
    pub instance_id: String,
    pub pane_generation: u64,
    pub conversation_key: Option<String>,
    pub expected_ancestor_pid: u32,
    pub expected_uid: u32,
    pub expires_ms: u64,
    pub grant_ttl_ms: u64,
    pub writable_kinds: BTreeSet<ContextKind>,
    pub consumed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapRedeemRequest {
    pub nonce: String,
    pub app_run_id: String,
    pub launch_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapRedeemReply {
    pub accepted: bool,
    pub error: Option<ErrorCode>,
    pub bound_connection_id: Option<String>,
}

pub struct BootstrapRegistry {
    records: HashMap<String, LaunchBootstrapRecord>,
    clock: SpikeClock,
    conn_seq: u64,
}

impl BootstrapRegistry {
    pub fn new(now_ms: u64) -> Self {
        Self::with_clock(SpikeClock::Fake(now_ms))
    }

    pub fn with_clock(clock: SpikeClock) -> Self {
        Self {
            records: HashMap::new(),
            clock,
            conn_seq: 0,
        }
    }

    pub fn advance_ms(&mut self, delta: u64) {
        self.clock.advance_ms(delta);
    }

    pub fn issue(
        &mut self,
        app_run_id: &str,
        workspace_id: &str,
        launch_id: &str,
        pane_generation: u64,
        expected_ancestor_pid: u32,
        ttl_ms: u64,
    ) -> Result<String, std::io::Error> {
        self.issue_scoped(IssueBootstrapSpec {
            app_run_id: app_run_id.into(),
            workspace_id: workspace_id.into(),
            thread_id: "th_hand_tracking".into(),
            launch_id: launch_id.into(),
            principal: format!("principal_{launch_id}"),
            author_label: format!("Agent {launch_id}"),
            provider: None,
            instance_id: format!("inst_{launch_id}"),
            pane_generation,
            conversation_key: Some(format!("conv_{launch_id}")),
            expected_ancestor_pid,
            nonce_ttl_ms: ttl_ms,
            grant_ttl_ms: 28_800_000,
            writable_kinds: Vec::new(),
        })
    }

    pub fn issue_scoped(&mut self, spec: IssueBootstrapSpec) -> Result<String, std::io::Error> {
        let nonce = generate_nonce_hex()?;
        let hash = sha256_hex(nonce.as_bytes());
        let now = self.clock.now_ms();
        self.records.insert(
            hash.clone(),
            LaunchBootstrapRecord {
                nonce_hash: hash,
                app_run_id: spec.app_run_id,
                workspace_id: spec.workspace_id,
                thread_id: spec.thread_id,
                launch_id: spec.launch_id,
                principal: spec.principal,
                author_label: spec.author_label,
                provider: spec.provider,
                instance_id: spec.instance_id,
                pane_generation: spec.pane_generation,
                conversation_key: spec.conversation_key,
                expected_ancestor_pid: spec.expected_ancestor_pid,
                expected_uid: current_uid(),
                expires_ms: now.saturating_add(spec.nonce_ttl_ms),
                grant_ttl_ms: spec.grant_ttl_ms,
                writable_kinds: spec.writable_kinds.into_iter().collect(),
                consumed: false,
            },
        );
        Ok(nonce)
    }

    pub fn redeem_cas(
        &mut self,
        req: &BootstrapRedeemRequest,
        peer_pid: u32,
        peer_uid: u32,
    ) -> Result<String, ContractError> {
        self.redeem_grant(req, peer_pid, peer_uid, 1)
            .map(|grant| grant.connection_id)
    }

    pub fn redeem_grant(
        &mut self,
        req: &BootstrapRedeemRequest,
        peer_pid: u32,
        peer_uid: u32,
        workspace_policy_epoch: u64,
    ) -> Result<ConnectionGrant, ContractError> {
        let hash = sha256_hex(req.nonce.as_bytes());
        let now = self.clock.now_ms();
        let Some(rec) = self.records.get_mut(&hash) else {
            return Err(ContractError::fatal(ErrorCode::Denied));
        };
        let valid = !rec.consumed
            && now <= rec.expires_ms
            && rec.app_run_id == req.app_run_id
            && rec.launch_id == req.launch_id
            && rec.expected_uid == peer_uid
            && is_descendant_of(peer_pid, rec.expected_ancestor_pid, 6);
        if !valid {
            return Err(ContractError::fatal(ErrorCode::Denied));
        }
        rec.consumed = true;
        self.conn_seq += 1;
        let conn_id = format!("conn_bound_{}", self.conn_seq);
        Ok(ConnectionGrant {
            binding_id: format!("bind_{conn_id}"),
            workspace_id: rec.workspace_id.clone(),
            thread_id: rec.thread_id.clone(),
            principal: rec.principal.clone(),
            author_label: rec.author_label.clone(),
            provider: rec.provider.clone(),
            instance_id: rec.instance_id.clone(),
            pane_generation: rec.pane_generation,
            connection_id: conn_id,
            conversation_key: rec.conversation_key.clone(),
            proof_level: ProofLevel::ExactConversation,
            binding_epoch: 1,
            policy_epoch: workspace_policy_epoch,
            can_read_list: true,
            can_read_metadata: true,
            can_read_body: true,
            can_supersede_any: false,
            writable_kinds: rec.writable_kinds.clone(),
            single_doc_ref: None,
            single_doc_consumed: false,
            expires_ms: now.saturating_add(rec.grant_ttl_ms),
            revoked: false,
        })
    }
}

pub struct UdsBootstrapEndpoint {
    pub socket_path: PathBuf,
    listener: UnixListener,
    registry: Arc<Mutex<BootstrapRegistry>>,
}

impl UdsBootstrapEndpoint {
    pub fn bind(
        runtime_dir: &Path,
        socket_name: &str,
        registry: Arc<Mutex<BootstrapRegistry>>,
    ) -> std::io::Result<Self> {
        create_private_dir(runtime_dir)?;
        let socket_path = runtime_dir.join(socket_name);
        if socket_path.exists() {
            std::fs::remove_file(&socket_path)?;
        }
        let listener = UnixListener::bind(&socket_path)?;
        std::fs::set_permissions(&socket_path, std::fs::Permissions::from_mode(0o600))?;
        Ok(Self {
            socket_path,
            listener,
            registry,
        })
    }

    pub fn serve_one(&self) -> std::io::Result<BootstrapRedeemReply> {
        let (stream, _) = self.listener.accept()?;
        handle_uds_client(stream, &self.registry)
    }

    pub fn cleanup(&self) -> std::io::Result<()> {
        if self.socket_path.exists() {
            std::fs::remove_file(&self.socket_path)?;
        }
        Ok(())
    }
}

fn handle_uds_client(
    stream: UnixStream,
    registry: &Arc<Mutex<BootstrapRegistry>>,
) -> std::io::Result<BootstrapRedeemReply> {
    let cred = peer_credentials(&stream)?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let reply = match serde_json::from_str::<BootstrapRedeemRequest>(line.trim()) {
        Ok(req) => match registry.lock() {
            Ok(mut guard) => match guard.redeem_cas(&req, cred.pid, cred.uid) {
                Ok(conn_id) => BootstrapRedeemReply {
                    accepted: true,
                    error: None,
                    bound_connection_id: Some(conn_id),
                },
                Err(err) => BootstrapRedeemReply {
                    accepted: false,
                    error: Some(err.code),
                    bound_connection_id: None,
                },
            },
            Err(_) => BootstrapRedeemReply {
                accepted: false,
                error: Some(ErrorCode::Busy),
                bound_connection_id: None,
            },
        },
        Err(_) => BootstrapRedeemReply {
            accepted: false,
            error: Some(ErrorCode::Invalid),
            bound_connection_id: None,
        },
    };
    let mut writer = stream;
    let encoded = serde_json::to_string(&reply)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    writer.write_all(encoded.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()?;
    Ok(reply)
}

pub fn redeem_over_uds(
    socket_path: &Path,
    req: &BootstrapRedeemRequest,
) -> std::io::Result<BootstrapRedeemReply> {
    let mut stream = UnixStream::connect(socket_path)?;
    let encoded = serde_json::to_string(req)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    stream.write_all(encoded.as_bytes())?;
    stream.write_all(b"\n")?;
    stream.flush()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    serde_json::from_str(line.trim())
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))
}
