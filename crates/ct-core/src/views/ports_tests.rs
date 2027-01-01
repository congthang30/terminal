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
    }];
    assert!(verify_listening_port_owner(&entries, 4242, 8080, "node").is_ok());
    assert!(verify_listening_port_owner(&entries, 4242, 8080, "python").is_err());
    assert!(verify_listening_port_owner(&entries, 4242, 9090, "node").is_err());
    assert!(verify_listening_port_owner(&entries, 9999, 8080, "node").is_err());
}
