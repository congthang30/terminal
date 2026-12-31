use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::context::bootstrap::{BootstrapGrantPayload, BootstrapRegistry, ManualPairFingerprint};
use crate::context::error::{ContextError, WireContextError};
use crate::context::identity::{AppRunId, ConnectionId};

pub const MAX_BOOTSTRAP_FRAME_BYTES: usize = 8 * 1024;
pub const BOOTSTRAP_SOCKET_ENV_VAR: &str = "CT_CONTEXT_BOOTSTRAP_SOCKET";

pub fn default_bootstrap_socket_path() -> Result<PathBuf, ContextError> {
    if let Ok(raw) = std::env::var(BOOTSTRAP_SOCKET_ENV_VAR) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return Ok(PathBuf::from(trimmed));
        }
    }
    let base = dirs::data_local_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join(".local").join("share")))
        .ok_or_else(|| ContextError::denied("unable to resolve local data dir"))?;
    Ok(base
        .join("ct-terminal")
        .join("context")
        .join("bootstrap.sock"))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BootstrapIpcRequest {
    Redeem {
        app_run_id: AppRunId,
        launch_id: String,
        nonce_hex: String,
    },
    TryManagedBind {
        #[serde(default)]
        provider_hint: Option<String>,
    },
    RegisterManualPair {
        connection_id: ConnectionId,
        #[serde(default)]
        provider_hint: Option<String>,
    },
    PollManualPair {
        pair_id: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum BootstrapIpcResponse {
    Granted { payload: BootstrapGrantPayload },
    NotManaged,
    PairFingerprint { info: ManualPairFingerprint },
    PairPending,
    Error { error: WireContextError },
}

#[cfg(unix)]
pub struct BootstrapIpcServer {
    socket_path: PathBuf,
    stop: Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

#[cfg(unix)]
impl BootstrapIpcServer {
    pub fn start(
        socket_path: PathBuf,
        registry: Arc<Mutex<BootstrapRegistry>>,
    ) -> Result<Self, ContextError> {
        use std::os::unix::net::UnixListener;
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::time::Duration;

        if let Some(parent) = socket_path.parent() {
            crate::context::registry::ensure_private_dir(parent)?;
        }
        if socket_path.exists()
            && let Err(err) = std::fs::remove_file(&socket_path)
        {
            tracing::debug!(error = %err, "cleanup stale bootstrap socket failed");
        }
        let listener = UnixListener::bind(&socket_path)
            .map_err(|_| ContextError::denied("failed to bind bootstrap socket"))?;
        crate::context::registry::set_private_file_mode(&socket_path)?;
        listener
            .set_nonblocking(true)
            .map_err(|_| ContextError::invalid("failed to configure bootstrap listener"))?;

        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = Arc::clone(&stop);
        let handle = std::thread::Builder::new()
            .name("ct-ctx-bootstrap".to_string())
            .spawn(move || {
                while !stop_bg.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            if stream.set_nonblocking(false).is_ok() {
                                handle_unix_client(stream, &registry);
                            }
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            })
            .map_err(|_| ContextError::busy("failed to spawn bootstrap server"))?;

        Ok(Self {
            socket_path,
            stop,
            handle: Some(handle),
        })
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    pub fn stop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(handle) = self.handle.take()
            && handle.join().is_err()
        {
            tracing::debug!("bootstrap server thread panicked on stop");
        }
        if self.socket_path.exists()
            && let Err(err) = std::fs::remove_file(&self.socket_path)
        {
            tracing::debug!(error = %err, "cleanup bootstrap socket failed");
        }
    }
}

#[cfg(unix)]
impl Drop for BootstrapIpcServer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(unix)]
fn handle_unix_client(
    mut stream: std::os::unix::net::UnixStream,
    registry: &Arc<Mutex<BootstrapRegistry>>,
) {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::time::Duration;

    if stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .is_err()
        || stream
            .set_write_timeout(Some(Duration::from_secs(2)))
            .is_err()
    {
        return;
    }
    let Ok((peer_uid, peer_pid)) = crate::pty::platform_ipc::unix_peer_credentials(&stream) else {
        return;
    };
    let mut line = String::new();
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned.take(MAX_BOOTSTRAP_FRAME_BYTES as u64));
    if reader.read_line(&mut line).is_err() || line.trim().is_empty() {
        return;
    }
    let resp = match serde_json::from_str::<BootstrapIpcRequest>(line.trim()) {
        Ok(req) => dispatch_bootstrap_request(req, peer_uid, peer_pid, registry),
        Err(_) => BootstrapIpcResponse::Error {
            error: ContextError::invalid("malformed bootstrap frame").to_wire(),
        },
    };
    if let Ok(mut raw) = serde_json::to_vec(&resp) {
        raw.push(b'\n');
        if let Err(err) = stream.write_all(&raw) {
            tracing::debug!(error = %err, "bootstrap reply write failed");
        }
    }
}

#[cfg(unix)]
fn dispatch_bootstrap_request(
    req: BootstrapIpcRequest,
    peer_uid: u32,
    peer_pid: u32,
    registry: &Arc<Mutex<BootstrapRegistry>>,
) -> BootstrapIpcResponse {
    let Ok(mut reg) = registry.lock() else {
        return BootstrapIpcResponse::Error {
            error: ContextError::busy("registry lock poisoned").to_wire(),
        };
    };
    match req {
        BootstrapIpcRequest::Redeem {
            app_run_id,
            launch_id,
            nonce_hex,
        } => match reg.redeem(&app_run_id, &launch_id, &nonce_hex, peer_uid, peer_pid) {
            Ok(payload) => BootstrapIpcResponse::Granted { payload },
            Err(err) => BootstrapIpcResponse::Error {
                error: err.to_wire(),
            },
        },
        BootstrapIpcRequest::TryManagedBind { provider_hint } => {
            match reg.try_bind_managed_descendant(peer_uid, peer_pid, provider_hint.as_deref()) {
                Ok(Some(payload)) => BootstrapIpcResponse::Granted { payload },
                Ok(None) => BootstrapIpcResponse::NotManaged,
                Err(err) => BootstrapIpcResponse::Error {
                    error: err.to_wire(),
                },
            }
        }
        BootstrapIpcRequest::RegisterManualPair {
            connection_id,
            provider_hint,
        } => match reg.register_manual_pair(connection_id, peer_uid, peer_pid, provider_hint) {
            Ok(info) => BootstrapIpcResponse::PairFingerprint { info },
            Err(err) => BootstrapIpcResponse::Error {
                error: err.to_wire(),
            },
        },
        BootstrapIpcRequest::PollManualPair { pair_id } => {
            match reg.poll_manual_pair(&pair_id, peer_uid, peer_pid) {
                Ok(Some(payload)) => BootstrapIpcResponse::Granted { payload },
                Ok(None) => BootstrapIpcResponse::PairPending,
                Err(err) => BootstrapIpcResponse::Error {
                    error: err.to_wire(),
                },
            }
        }
    }
}

#[cfg(unix)]
pub fn send_bootstrap_request(
    socket_path: &Path,
    request: &BootstrapIpcRequest,
) -> Result<BootstrapIpcResponse, ContextError> {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::os::unix::net::UnixStream;
    use std::time::Duration;

    let mut stream = UnixStream::connect(socket_path)
        .map_err(|_| ContextError::unbound("bootstrap endpoint unavailable"))?;
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .map_err(|_| ContextError::unbound("bootstrap read timeout config failed"))?;
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .map_err(|_| ContextError::unbound("bootstrap write timeout config failed"))?;
    let mut payload =
        serde_json::to_vec(request).map_err(|_| ContextError::invalid("encode failed"))?;
    payload.push(b'\n');
    stream
        .write_all(&payload)
        .map_err(|_| ContextError::unbound("bootstrap write failed"))?;
    let mut line = String::new();
    let mut reader = BufReader::new(stream.take(MAX_BOOTSTRAP_FRAME_BYTES as u64));
    reader
        .read_line(&mut line)
        .map_err(|_| ContextError::unbound("bootstrap read failed"))?;
    serde_json::from_str(line.trim())
        .map_err(|_| ContextError::incompatible("invalid bootstrap reply"))
}

#[cfg(not(unix))]
pub fn send_bootstrap_request(
    _socket_path: &Path,
    _request: &BootstrapIpcRequest,
) -> Result<BootstrapIpcResponse, ContextError> {
    Err(ContextError::incompatible(
        "bootstrap UDS requires Unix; use manual pairing",
    ))
}
