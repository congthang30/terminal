#[cfg(target_os = "linux")]
use std::collections::{HashMap, HashSet};
#[cfg(target_os = "linux")]
use std::fs;
#[cfg(any(target_os = "linux", test))]
use std::net::{Ipv4Addr, Ipv6Addr};

use serde::Serialize;

use crate::error::AppError;

#[cfg(target_os = "linux")]
const TCP_LISTEN_STATE: &str = "0A";
#[cfg(target_os = "linux")]
const UDP_BOUND_STATE: &str = "07";
#[cfg(target_os = "linux")]
const MAX_CMDLINE_LEN: usize = 160;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PortEntry {
    pub protocol: String,
    pub address: String,
    pub port: u16,
    pub state: String,
    pub pid: Option<u32>,
    pub process_name: Option<String>,
    pub command_line: Option<String>,
    pub process_start_ticks: Option<u64>,
}

#[cfg(any(target_os = "linux", test))]
struct RawSocketRow {
    protocol: &'static str,
    address: String,
    port: u16,
    state: &'static str,
    inode: u64,
}

#[cfg(target_os = "linux")]
struct ProcessInfo {
    pid: u32,
    name: String,
    cmdline: String,
    start_ticks: Option<u64>,
}

#[cfg(target_os = "linux")]
pub fn list_listening_ports() -> Result<Vec<PortEntry>, AppError> {
    let sources: [(&str, &str, &str, &str, bool); 4] = [
        ("/proc/net/tcp", "TCP", TCP_LISTEN_STATE, "LISTEN", false),
        ("/proc/net/tcp6", "TCP6", TCP_LISTEN_STATE, "LISTEN", true),
        ("/proc/net/udp", "UDP", UDP_BOUND_STATE, "UNCONN", false),
        ("/proc/net/udp6", "UDP6", UDP_BOUND_STATE, "UNCONN", true),
    ];

    let mut rows = Vec::new();
    for (path, proto, expected, label, is_v6) in sources {
        if let Ok(contents) = fs::read_to_string(path) {
            rows.extend(parse_proc_net_table(
                &contents, proto, expected, label, is_v6,
            ));
        }
    }
    let wanted_inodes: HashSet<u64> = rows
        .iter()
        .filter(|r| r.inode > 0)
        .map(|r| r.inode)
        .collect();
    let inode_map = scan_proc_socket_owners(&wanted_inodes);

    let mut entries: Vec<PortEntry> = rows
        .into_iter()
        .map(|row| {
            let owner = inode_map.get(&row.inode);
            PortEntry {
                protocol: row.protocol.to_string(),
                address: row.address,
                port: row.port,
                state: row.state.to_string(),
                pid: owner.map(|info| info.pid),
                process_name: owner.map(|info| info.name.clone()),
                command_line: owner.map(|info| info.cmdline.clone()),
                process_start_ticks: owner.and_then(|info| info.start_ticks),
            }
        })
        .collect();

    entries
        .sort_by(|l, r| (l.port, &l.protocol, &l.address).cmp(&(r.port, &r.protocol, &r.address)));
    entries.dedup();
    Ok(entries)
}

#[cfg(not(target_os = "linux"))]
pub fn list_listening_ports() -> Result<Vec<PortEntry>, AppError> {
    Ok(Vec::new())
}

pub fn kill_process_by_pid(pid: u32) -> Result<(), AppError> {
    if pid <= 1 || pid == std::process::id() {
        return Err(AppError::Validation(format!(
            "refusing to terminate protected PID {pid}"
        )));
    }
    crate::pty::platform::signal_process_term(pid)
        .map_err(|err| AppError::PtyIo(format!("failed to stop PID {pid}: {err}")))?;
    tracing::info!(pid, "sent SIGTERM to listening port process");
    Ok(())
}

pub fn verify_listening_port_owner(
    entries: &[PortEntry],
    pid: u32,
    expected_port: u16,
    expected_process: &str,
    expected_start_ticks: Option<u64>,
) -> Result<(), AppError> {
    let Some(expected_ticks) = expected_start_ticks else {
        return Err(AppError::Validation(format!(
            "cannot verify start time for PID {pid} ('{expected_process}') on port {expected_port}; aborted SIGTERM"
        )));
    };
    let ok = entries.iter().any(|e| {
        e.pid == Some(pid)
            && e.port == expected_port
            && e.process_name.as_deref().unwrap_or("system") == expected_process
            && e.process_start_ticks == Some(expected_ticks)
    });
    if ok {
        return Ok(());
    }
    Err(AppError::Validation(format!(
        "PID {pid} ('{expected_process}') is no longer verified on port {expected_port}; aborted SIGTERM"
    )))
}

pub fn kill_verified_port_process(
    pid: u32,
    expected_port: u16,
    expected_process: &str,
    expected_start_ticks: Option<u64>,
) -> Result<(), AppError> {
    let fresh = list_listening_ports()?;
    verify_listening_port_owner(
        &fresh,
        pid,
        expected_port,
        expected_process,
        expected_start_ticks,
    )?;
    kill_process_by_pid(pid)
}

#[cfg(any(target_os = "linux", test))]
fn parse_proc_net_table(
    contents: &str,
    protocol: &'static str,
    expected_state: &str,
    state_label: &'static str,
    is_ipv6: bool,
) -> Vec<RawSocketRow> {
    let mut rows = Vec::new();
    for line in contents.lines().skip(1) {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let (Some(local), Some(state), Some(inode_str)) =
            (fields.get(1), fields.get(3), fields.get(9))
        else {
            continue;
        };
        if *state != expected_state {
            continue;
        }
        let Some((address, port)) = parse_hex_endpoint(local, is_ipv6) else {
            continue;
        };
        if port == 0 {
            continue;
        }
        let inode = inode_str.parse::<u64>().unwrap_or(0);
        rows.push(RawSocketRow {
            protocol,
            address,
            port,
            state: state_label,
            inode,
        });
    }
    rows
}

#[cfg(any(target_os = "linux", test))]
fn parse_hex_endpoint(endpoint: &str, is_ipv6: bool) -> Option<(String, u16)> {
    let (hex, port_hex) = endpoint.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let address = if !is_ipv6 {
        (hex.len() == 8).then_some(())?;
        Ipv4Addr::from(u32::from_str_radix(hex, 16).ok()?.to_be()).to_string()
    } else {
        (hex.len() == 32).then_some(())?;
        let mut bytes = [0u8; 16];
        for g in 0..4 {
            let word = u32::from_str_radix(&hex[g * 8..(g + 1) * 8], 16).ok()?;
            bytes[g * 4..(g + 1) * 4].copy_from_slice(&word.to_ne_bytes());
        }
        Ipv6Addr::from(bytes).to_string()
    };
    Some((address, port))
}

#[cfg(target_os = "linux")]
fn scan_proc_socket_owners(wanted_inodes: &HashSet<u64>) -> HashMap<u64, ProcessInfo> {
    let mut owners = HashMap::new();
    if wanted_inodes.is_empty() {
        return owners;
    }
    let Ok(proc_entries) = fs::read_dir("/proc") else {
        return owners;
    };
    for entry in proc_entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        let fd_dir = entry.path().join("fd");
        let Ok(fds) = fs::read_dir(&fd_dir) else {
            continue;
        };
        for fd_entry in fds.flatten() {
            let Ok(target) = fs::read_link(fd_entry.path()) else {
                continue;
            };
            let Some(inode) = extract_socket_inode(&target.to_string_lossy()) else {
                continue;
            };
            if wanted_inodes.contains(&inode) && !owners.contains_key(&inode) {
                owners.insert(inode, read_process_info(pid, &entry.path()));
            }
        }
    }
    owners
}

#[cfg(target_os = "linux")]
fn extract_socket_inode(link_target: &str) -> Option<u64> {
    let inner = link_target.strip_prefix("socket:[")?.strip_suffix(']')?;
    inner.parse::<u64>().ok()
}

#[cfg(target_os = "linux")]
fn read_process_info(pid: u32, proc_path: &std::path::Path) -> ProcessInfo {
    let name = fs::read_to_string(proc_path.join("comm"))
        .map(|text| text.trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let raw = fs::read(proc_path.join("cmdline")).unwrap_or_default();
    let full = raw
        .split(|&b| b == 0)
        .filter(|p| !p.is_empty())
        .map(|p| String::from_utf8_lossy(p).into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    let cmdline = if full.chars().count() > MAX_CMDLINE_LEN {
        format!(
            "{}…",
            full.chars().take(MAX_CMDLINE_LEN).collect::<String>()
        )
    } else if full.is_empty() {
        name.clone()
    } else {
        full
    };
    let start_ticks = fs::read_to_string(proc_path.join("stat"))
        .ok()
        .and_then(|s| parse_proc_stat_start_ticks(&s));
    ProcessInfo {
        pid,
        name,
        cmdline,
        start_ticks,
    }
}

#[cfg(any(target_os = "linux", test))]
pub(crate) fn parse_proc_stat_start_ticks(stat: &str) -> Option<u64> {
    stat.rsplit_once(')')?
        .1
        .split_whitespace()
        .nth(19)?
        .parse::<u64>()
        .ok()
}

#[cfg(test)]
#[path = "ports_tests.rs"]
mod tests;
