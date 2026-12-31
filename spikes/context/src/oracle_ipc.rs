use std::io::{self, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::oracle_proto::{
    BoundedLine, MAX_IPC_LINE_BYTES, OracleRequest, OracleResponse, PairInfoReply,
    read_bounded_line,
};
use crate::pairing::{BootstrapRegistry, ManualPairingSession};
use crate::pairing_os::{PeerCred, create_private_dir, current_uid, peer_credentials};
use crate::store::OracleStore;
use crate::types::{ContractError, ErrorCode, SpikeClock};

pub struct SharedOracleState {
    pub store: OracleStore,
    pub bootstrap: BootstrapRegistry,
    pub pairing_window: Option<ManualPairingSession>,
    pub owner_uid: u32,
}

impl SharedOracleState {
    pub fn new(store: OracleStore, clock: SpikeClock) -> Self {
        Self {
            store,
            bootstrap: BootstrapRegistry::with_clock(clock),
            pairing_window: None,
            owner_uid: current_uid(),
        }
    }
}

pub struct SharedOracleServer {
    pub socket_path: PathBuf,
    listener: UnixListener,
    state: Arc<Mutex<SharedOracleState>>,
    shutdown: Arc<AtomicBool>,
}

impl SharedOracleServer {
    pub fn bind(socket_path: &Path, state: SharedOracleState) -> io::Result<Self> {
        if let Some(parent) = socket_path.parent() {
            create_private_dir(parent)?;
        }
        if socket_path.exists() {
            std::fs::remove_file(socket_path)?;
        }
        let listener = UnixListener::bind(socket_path)?;
        std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))?;
        Ok(Self {
            socket_path: socket_path.to_path_buf(),
            listener,
            state: Arc::new(Mutex::new(state)),
            shutdown: Arc::new(AtomicBool::new(false)),
        })
    }

    pub fn run(self) -> io::Result<()> {
        for incoming in self.listener.incoming() {
            let stream = match incoming {
                Ok(s) => s,
                Err(_) if self.shutdown.load(Ordering::Acquire) => break,
                Err(err) => return Err(err),
            };
            if self.shutdown.load(Ordering::Acquire) {
                break;
            }
            let state = Arc::clone(&self.state);
            let shutdown = Arc::clone(&self.shutdown);
            let sock = self.socket_path.clone();
            thread::spawn(move || {
                let res = serve_connection(stream, &state, &shutdown, &sock);
                drop(res);
            });
        }
        cleanup_socket(&self.socket_path);
        Ok(())
    }
}

fn serve_connection(
    stream: UnixStream,
    state: &Arc<Mutex<SharedOracleState>>,
    shutdown: &Arc<AtomicBool>,
    socket_path: &Path,
) -> io::Result<()> {
    let cred = peer_credentials(&stream)?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut writer = stream;
    loop {
        match read_bounded_line(&mut reader, MAX_IPC_LINE_BYTES)? {
            BoundedLine::Eof => break,
            BoundedLine::TooLarge => {
                write_resp(
                    &mut writer,
                    &OracleResponse::BoundConnection(Err(ContractError::fatal(
                        ErrorCode::TooLarge,
                    ))),
                )?;
                break;
            }
            BoundedLine::Line(line) if line.is_empty() => continue,
            BoundedLine::Line(line) => {
                let req: OracleRequest = serde_json::from_str(&line)
                    .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                let is_shutdown = matches!(req, OracleRequest::Shutdown);
                let resp = dispatch_request(state, cred, req);
                write_resp(&mut writer, &resp)?;
                if is_shutdown {
                    shutdown.store(true, Ordering::Release);
                    let wake = UnixStream::connect(socket_path);
                    drop(wake);
                    break;
                }
            }
        }
    }
    Ok(())
}

fn dispatch_request(
    state: &Arc<Mutex<SharedOracleState>>,
    cred: PeerCred,
    req: OracleRequest,
) -> OracleResponse {
    let Ok(mut guard) = state.lock() else {
        return OracleResponse::BoundConnection(Err(ContractError::retryable(ErrorCode::Busy)));
    };
    if cred.uid != guard.owner_uid {
        return OracleResponse::BoundConnection(Err(ContractError::fatal(ErrorCode::Denied)));
    }
    match req {
        OracleRequest::Search {
            connection_id,
            query,
        } => OracleResponse::Search(guard.store.search(&connection_id, &query)),
        OracleRequest::Read {
            connection_id,
            request,
        } => OracleResponse::Read(guard.store.read(&connection_id, &request).map(Box::new)),
        OracleRequest::Publish {
            connection_id,
            namespace,
            operation_key,
            request,
        } => OracleResponse::Publish(guard.store.publish(
            &connection_id,
            &namespace,
            &operation_key,
            &request,
        )),
        OracleRequest::PairInfo { connection_id } => {
            OracleResponse::PairInfo(handle_pair_info(&guard, connection_id.as_deref()))
        }
        OracleRequest::IsPairWindowOpen => {
            let now = guard.store.now_ms();
            let open = guard
                .pairing_window
                .as_ref()
                .is_some_and(|w| w.is_open(now));
            OracleResponse::PairWindowOpen(open)
        }
        OracleRequest::RedeemBootstrap(boot) => {
            OracleResponse::BoundConnection(handle_redeem(&mut guard, &boot, cred))
        }
        OracleRequest::IssueBootstrap(spec) => OracleResponse::IssuedNonce(
            guard
                .bootstrap
                .issue_scoped(spec)
                .map_err(|_| ContractError::fatal(ErrorCode::Busy)),
        ),
        OracleRequest::RevokeConnection { connection_id } => {
            guard.store.revoke_connection(&connection_id);
            OracleResponse::Ack
        }
        OracleRequest::SetPaneGeneration {
            instance_id,
            generation,
        } => {
            guard
                .store
                .set_active_pane_generation(&instance_id, generation);
            OracleResponse::Ack
        }
        OracleRequest::NotifyConversationChanged {
            instance_id,
            conversation_key,
        } => {
            guard
                .store
                .notify_conversation_changed(&instance_id, &conversation_key);
            OracleResponse::Ack
        }
        OracleRequest::AdvanceClockMs { delta_ms } => {
            guard.store.advance_ms(delta_ms);
            guard.bootstrap.advance_ms(delta_ms);
            OracleResponse::Ack
        }
        OracleRequest::OpenPairWindow { ttl_ms } => {
            let now = guard.store.now_ms();
            guard.pairing_window = ManualPairingSession::open(now, ttl_ms).ok();
            OracleResponse::Ack
        }
        OracleRequest::ClosePairWindow => {
            if let Some(w) = guard.pairing_window.as_mut() {
                w.close();
            }
            OracleResponse::Ack
        }
        OracleRequest::GetStats { workspace_id } => OracleResponse::Stats {
            mutation_count: guard.store.mutation_count,
            workspace_revision: guard
                .store
                .workspaces
                .get(&workspace_id)
                .map(|w| w.current_revision)
                .unwrap_or(0),
        },
        OracleRequest::Shutdown => OracleResponse::Ack,
    }
}

fn handle_pair_info(
    guard: &SharedOracleState,
    connection_id: Option<&str>,
) -> Result<PairInfoReply, ContractError> {
    if connection_id.is_some() {
        return Err(ContractError::fatal(ErrorCode::Denied));
    }
    let Some(w) = &guard.pairing_window else {
        return Err(ContractError::fatal(ErrorCode::Denied));
    };
    if !w.is_open(guard.store.now_ms()) {
        return Err(ContractError::fatal(ErrorCode::Denied));
    }
    Ok(PairInfoReply {
        fingerprint: w.public_fingerprint.clone(),
        expires_ms: w.expires_ms,
    })
}

fn handle_redeem(
    guard: &mut SharedOracleState,
    req: &crate::pairing::BootstrapRedeemRequest,
    cred: PeerCred,
) -> Result<String, ContractError> {
    let provisional = guard.bootstrap.redeem_grant(req, cred.pid, cred.uid, 1)?;
    let Some(ws) = guard.store.workspaces.get(&provisional.workspace_id) else {
        return Err(ContractError::fatal(ErrorCode::Denied));
    };
    if !ws.enabled || !ws.threads.contains_key(&provisional.thread_id) {
        return Err(ContractError::fatal(ErrorCode::Denied));
    }
    if let Some(&live_gen) = guard
        .store
        .active_pane_generations
        .get(&provisional.instance_id)
        && live_gen != provisional.pane_generation
    {
        return Err(ContractError::fatal(ErrorCode::Denied));
    }
    let mut grant = provisional;
    grant.policy_epoch = ws.policy_epoch;
    let conn_id = grant.connection_id.clone();
    guard.store.insert_grant(grant);
    Ok(conn_id)
}

fn write_resp(writer: &mut UnixStream, resp: &OracleResponse) -> io::Result<()> {
    let encoded =
        serde_json::to_string(resp).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
    writer.write_all(encoded.as_bytes())?;
    writer.write_all(b"\n")?;
    writer.flush()
}

fn cleanup_socket(path: &Path) {
    if path.exists() {
        let res = std::fs::remove_file(path);
        drop(res);
    }
}
