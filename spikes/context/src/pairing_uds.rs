use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::pairing::{BootstrapRedeemReply, BootstrapRedeemRequest, BootstrapRegistry};
use crate::pairing_os::{create_private_dir, peer_credentials};
use crate::types::ErrorCode;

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
