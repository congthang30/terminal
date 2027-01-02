use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::context::error::ContextError;
use crate::context::identity::AppRunId;
use crate::context::policy::ContextClock;
use crate::context::registry::{ensure_private_dir, write_private_file_atomic};
use crate::pty::platform_ipc::read_linux_process_start_time;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostEndpointRecord {
    pub app_run_id: AppRunId,
    pub pid: u32,
    pub start_time: Option<u64>,
    pub socket_path: PathBuf,
    pub started_ms: i64,
}

pub fn instance_socket_path_for(base_socket: &Path, app_run_id: &AppRunId) -> PathBuf {
    let parent = base_socket
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let short: String = app_run_id
        .as_str()
        .strip_prefix("run_")
        .unwrap_or(app_run_id.as_str())
        .chars()
        .take(10)
        .collect();
    parent.join(format!("b-{short}.sock"))
}

pub fn discovery_dir_for(base_socket: &Path) -> PathBuf {
    let parent = base_socket
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    parent.join("hosts.d")
}

#[cfg(unix)]
pub fn is_unix_socket_live(path: &Path) -> bool {
    use std::os::unix::net::UnixStream;
    UnixStream::connect(path).is_ok()
}

#[cfg(not(unix))]
pub fn is_unix_socket_live(_path: &Path) -> bool {
    false
}

pub fn register_host_endpoint(
    base_socket: &Path,
    instance_sock: &Path,
    app_run_id: &AppRunId,
) -> Result<PathBuf, ContextError> {
    let dir = discovery_dir_for(base_socket);
    ensure_private_dir(&dir)?;
    prune_stale_endpoints(&dir);

    let pid = std::process::id();
    let rec = HostEndpointRecord {
        app_run_id: app_run_id.clone(),
        pid,
        start_time: read_linux_process_start_time(pid),
        socket_path: instance_sock.to_path_buf(),
        started_ms: ContextClock::System.now_ms(),
    };
    let dest = dir.join(format!("{}.json", app_run_id.as_str()));
    let tmp = dir.join(format!("{}.tmp", app_run_id.as_str()));
    let raw = serde_json::to_vec(&rec).map_err(|_| ContextError::invalid("endpoint encode"))?;
    write_private_file_atomic(&tmp, &dest, &raw)?;

    #[cfg(unix)]
    link_base_socket_if_free(base_socket, instance_sock);
    Ok(dest)
}

pub fn unregister_host_endpoint(base_socket: &Path, instance_sock: &Path, app_run_id: &AppRunId) {
    let dir = discovery_dir_for(base_socket);
    let rec_path = dir.join(format!("{}.json", app_run_id.as_str()));
    if rec_path.exists()
        && let Err(err) = fs::remove_file(&rec_path)
    {
        tracing::debug!(error = %err, "remove host discovery record failed");
    }
    #[cfg(unix)]
    {
        if fs::read_link(base_socket).is_ok_and(|target| target == instance_sock)
            && let Err(err) = fs::remove_file(base_socket)
        {
            tracing::debug!(error = %err, "remove owned base socket symlink failed");
        }
    }
    #[cfg(not(unix))]
    let _ = (base_socket, instance_sock);
}

pub fn discover_bootstrap_endpoints(configured_socket: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // If caller explicitly targeted a concrete instance socket (`b-*.sock`), only probe it.
    let is_explicit_instance = configured_socket
        .file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with("b-") && n.ends_with(".sock"));
    if is_explicit_instance {
        if is_unix_socket_live(configured_socket) {
            out.push(configured_socket.to_path_buf());
        }
        return out;
    }

    let dir = discovery_dir_for(configured_socket);
    if dir.is_dir() {
        prune_stale_endpoints(&dir);
        if let Ok(entries) = fs::read_dir(&dir) {
            let mut records = Vec::new();
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("json") {
                    continue;
                }
                if let Ok(raw) = fs::read(&path)
                    && let Ok(rec) = serde_json::from_slice::<HostEndpointRecord>(&raw)
                    && is_record_alive(&rec)
                {
                    records.push(rec);
                }
            }
            records.sort_by_key(|r| r.started_ms);
            for rec in records {
                let canon =
                    fs::canonicalize(&rec.socket_path).unwrap_or_else(|_| rec.socket_path.clone());
                if seen.insert(canon) {
                    out.push(rec.socket_path);
                }
            }
        }
    }

    if is_unix_socket_live(configured_socket) {
        let canon =
            fs::canonicalize(configured_socket).unwrap_or_else(|_| configured_socket.to_path_buf());
        if seen.insert(canon) {
            out.push(configured_socket.to_path_buf());
        }
    }
    out
}

#[cfg(unix)]
fn link_base_socket_if_free(base_socket: &Path, instance_sock: &Path) {
    use std::os::unix::fs::symlink;
    if symlink(instance_sock, base_socket).is_ok() {
        return;
    }
    // Never unlink a live base socket owned by another running CT-Terminal process!
    if is_unix_socket_live(base_socket) {
        return;
    }
    if fs::symlink_metadata(base_socket).is_ok_and(|m| !m.file_type().is_dir()) {
        remove_stale_file(base_socket);
        if let Err(err) = symlink(instance_sock, base_socket) {
            tracing::debug!(error = %err, "base socket symlink failed");
        }
    }
}

fn remove_stale_file(path: &Path) {
    if let Err(err) = fs::remove_file(path) {
        tracing::debug!(error = %err, "stale discovery cleanup failed");
    }
}

fn is_record_alive(rec: &HostEndpointRecord) -> bool {
    let socket_live = is_unix_socket_live(&rec.socket_path);
    #[cfg(target_os = "linux")]
    if socket_live
        && let Some(expected_start) = rec.start_time
        && read_linux_process_start_time(rec.pid) != Some(expected_start)
    {
        return false;
    }
    socket_live
}

fn prune_stale_endpoints(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read(&path) else {
            remove_stale_file(&path);
            continue;
        };
        match serde_json::from_slice::<HostEndpointRecord>(&raw) {
            Ok(rec) if is_record_alive(&rec) => {}
            Ok(rec) => {
                if !is_unix_socket_live(&rec.socket_path)
                    && fs::symlink_metadata(&rec.socket_path).is_ok_and(|m| !m.file_type().is_dir())
                {
                    remove_stale_file(&rec.socket_path);
                }
                remove_stale_file(&path);
            }
            Err(_) => remove_stale_file(&path),
        }
    }
}

#[cfg(unix)]
pub fn send_bootstrap_request(
    socket_path: &Path,
    request: &crate::context::bootstrap_ipc::BootstrapIpcRequest,
) -> Result<crate::context::bootstrap_ipc::BootstrapIpcResponse, ContextError> {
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
    let mut reader = BufReader::new(
        stream.take(crate::context::bootstrap_ipc::MAX_BOOTSTRAP_FRAME_BYTES as u64),
    );
    reader
        .read_line(&mut line)
        .map_err(|_| ContextError::unbound("bootstrap read failed"))?;
    serde_json::from_str(line.trim())
        .map_err(|_| ContextError::incompatible("invalid bootstrap reply"))
}

#[cfg(not(unix))]
pub fn send_bootstrap_request(
    _socket_path: &Path,
    _request: &crate::context::bootstrap_ipc::BootstrapIpcRequest,
) -> Result<crate::context::bootstrap_ipc::BootstrapIpcResponse, ContextError> {
    Err(ContextError::incompatible(
        "bootstrap UDS requires Unix; use manual pairing",
    ))
}
