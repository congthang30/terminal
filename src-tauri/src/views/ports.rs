use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};

use serde::Serialize;

use crate::error::AppError;

const TCP_LISTEN_STATE: &str = "0A";
const UDP_BOUND_STATE: &str = "07";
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
}

struct RawSocketRow {
    protocol: &'static str,
    address: String,
    port: u16,
    state: &'static str,
    inode: u64,
}

struct ProcessInfo {
    pid: u32,
    name: String,
    cmdline: String,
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
    for (path, proto, expected_state, state_label, is_ipv6) in sources {
        if let Ok(contents) = fs::read_to_string(path) {
            rows.extend(parse_proc_net_table(
                &contents,
                proto,
                expected_state,
                state_label,
                is_ipv6,
            ));
        }
    }

    let wanted_inodes: HashSet<u64> = rows
        .iter()
        .filter(|row| row.inode > 0)
        .map(|row| row.inode)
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
            }
        })
        .collect();

    entries.sort_by(|left, right| {
        left.port
            .cmp(&right.port)
            .then_with(|| left.protocol.cmp(&right.protocol))
            .then_with(|| left.address.cmp(&right.address))
    });
    entries.dedup();
    Ok(entries)
}

#[cfg(not(target_os = "linux"))]
pub fn list_listening_ports() -> Result<Vec<PortEntry>, AppError> {
    Ok(Vec::new())
}

#[cfg(unix)]
pub fn kill_process_by_pid(pid: u32) -> Result<(), AppError> {
    if pid <= 1 || pid == std::process::id() {
        return Err(AppError::Validation(format!(
            "refusing to terminate protected PID {pid}"
        )));
    }
    let raw_pid =
        i32::try_from(pid).map_err(|_| AppError::Validation(format!("PID {pid} out of range")))?;
    // SAFETY: `raw_pid` is validated > 1 so `kill` targets a single non-system process.
    let status = unsafe { libc::kill(raw_pid, libc::SIGTERM) };
    if status == 0 {
        tracing::info!(pid, "sent SIGTERM to listening port process");
        return Ok(());
    }
    let err = std::io::Error::last_os_error();
    Err(AppError::PtyIo(format!("failed to stop PID {pid}: {err}")))
}

#[cfg(not(unix))]
pub fn kill_process_by_pid(_pid: u32) -> Result<(), AppError> {
    Err(AppError::Validation(
        "stopping processes is only supported on Unix".to_string(),
    ))
}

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

fn parse_hex_endpoint(endpoint: &str, is_ipv6: bool) -> Option<(String, u16)> {
    let (addr_hex, port_hex) = endpoint.split_once(':')?;
    let port = u16::from_str_radix(port_hex, 16).ok()?;
    let address = if is_ipv6 {
        parse_ipv6_hex(addr_hex)?
    } else {
        parse_ipv4_hex(addr_hex)?
    };
    Some((address, port))
}

fn parse_ipv4_hex(hex: &str) -> Option<String> {
    if hex.len() != 8 {
        return None;
    }
    let raw = u32::from_str_radix(hex, 16).ok()?;
    Some(Ipv4Addr::from(raw.to_be()).to_string())
}

fn parse_ipv6_hex(hex: &str) -> Option<String> {
    if hex.len() != 32 {
        return None;
    }
    let mut bytes = [0u8; 16];
    for group in 0..4 {
        let slice = &hex[group * 8..(group + 1) * 8];
        let word = u32::from_str_radix(slice, 16).ok()?;
        let word_bytes = word.to_ne_bytes();
        bytes[group * 4..(group + 1) * 4].copy_from_slice(&word_bytes);
    }
    Some(Ipv6Addr::from(bytes).to_string())
}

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

fn extract_socket_inode(link_target: &str) -> Option<u64> {
    let inner = link_target.strip_prefix("socket:[")?.strip_suffix(']')?;
    inner.parse::<u64>().ok()
}

fn read_process_info(pid: u32, proc_path: &std::path::Path) -> ProcessInfo {
    let name = fs::read_to_string(proc_path.join("comm"))
        .map(|text| text.trim().to_string())
        .unwrap_or_else(|_| "unknown".to_string());
    let cmdline_raw = fs::read(proc_path.join("cmdline")).unwrap_or_default();
    let cmdline_full = cmdline_raw
        .split(|&byte| byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| String::from_utf8_lossy(part).into_owned())
        .collect::<Vec<_>>()
        .join(" ");
    let cmdline = if cmdline_full.chars().count() > MAX_CMDLINE_LEN {
        let truncated: String = cmdline_full.chars().take(MAX_CMDLINE_LEN).collect();
        format!("{truncated}…")
    } else if cmdline_full.is_empty() {
        name.clone()
    } else {
        cmdline_full
    };
    ProcessInfo { pid, name, cmdline }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn parses_ipv4_and_ipv6_proc_net_endpoints() {
        assert_eq!(
            parse_hex_endpoint("0100007F:058C", false),
            Some(("127.0.0.1".to_string(), 1420))
        );
        assert_eq!(
            parse_hex_endpoint("00000000:0050", false),
            Some(("0.0.0.0".to_string(), 80))
        );
        assert_eq!(
            parse_hex_endpoint("00000000000000000000000000000000:0BBA", true),
            Some(("::".to_string(), 3002))
        );
        assert_eq!(
            parse_hex_endpoint("00000000000000000000000001000000:058C", true),
            Some(("::1".to_string(), 1420))
        );
    }

    #[test]
    fn detects_live_ephemeral_tcp_listener_with_current_pid() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let bound_port = listener.local_addr().unwrap().port();
        let ports = list_listening_ports().unwrap();
        let found = ports
            .iter()
            .find(|entry| entry.port == bound_port && entry.protocol == "TCP");
        assert!(found.is_some(), "expected bound port {bound_port} in list");
        assert_eq!(found.unwrap().pid, Some(std::process::id()));
        drop(listener);
    }
}
