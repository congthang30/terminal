#[cfg(target_os = "linux")]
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

#[cfg(target_os = "linux")]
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

#[test]
fn verify_listening_port_owner_rejects_recycled_pid_or_changed_port() {
    let entries = vec![PortEntry {
        protocol: "TCP".to_string(),
        address: "127.0.0.1".to_string(),
        port: 8080,
        state: "LISTEN".to_string(),
        pid: Some(4242),
        process_name: Some("node".to_string()),
        command_line: Some("node server.js".to_string()),
        process_start_ticks: Some(123_456),
    }];
    assert!(verify_listening_port_owner(&entries, 4242, 8080, "node", Some(123_456)).is_ok());
    assert!(verify_listening_port_owner(&entries, 4242, 8080, "node", Some(999_999)).is_err());
    assert!(verify_listening_port_owner(&entries, 4242, 8080, "node", None).is_err());
    assert!(verify_listening_port_owner(&entries, 4242, 8080, "python", Some(123_456)).is_err());
    assert!(verify_listening_port_owner(&entries, 4242, 9090, "node", Some(123_456)).is_err());
    assert!(verify_listening_port_owner(&entries, 9999, 8080, "node", Some(123_456)).is_err());
}

#[test]
fn verify_listening_port_owner_rejects_unknown_start_ticks() {
    let entries = vec![PortEntry {
        protocol: "TCP".to_string(),
        address: "127.0.0.1".to_string(),
        port: 8080,
        state: "LISTEN".to_string(),
        pid: Some(4242),
        process_name: Some("node".to_string()),
        command_line: Some("node server.js".to_string()),
        process_start_ticks: None,
    }];
    assert!(verify_listening_port_owner(&entries, 4242, 8080, "node", None).is_err());
    assert!(verify_listening_port_owner(&entries, 4242, 8080, "node", Some(123_456)).is_err());
}

#[test]
fn parses_linux_proc_stat_start_ticks_even_with_parens_in_comm() {
    let sample =
        "4242 (node (v22)) S 1 4242 4242 0 -1 4194304 1 0 0 0 10 2 0 0 20 0 1 0 987654 0 0";
    assert_eq!(parse_proc_stat_start_ticks(sample), Some(987_654));
}
