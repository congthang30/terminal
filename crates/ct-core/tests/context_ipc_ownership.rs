#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::sync::{Arc, Barrier};

use ct_core::context::{
    BootstrapIpcRequest, BootstrapIpcResponse, SharedStateRuntime, WorkspaceId,
    send_bootstrap_request,
};

#[test]
fn p1_01_second_host_never_unlinks_or_hijacks_live_first_host_socket() {
    let tmp = tempfile::tempdir().expect("tmp");
    let base_sock = tmp.path().join("run").join("bootstrap.sock");
    let db_a = tmp.path().join("ws_a").join("context.sqlite");
    let db_b = tmp.path().join("ws_b").join("context.sqlite");
    let ws_a = WorkspaceId::parse("ws_ipc_a").expect("ws_a");
    let ws_b = WorkspaceId::parse("ws_ipc_b").expect("ws_b");

    let host_a = SharedStateRuntime::new(base_sock.clone()).expect("host a");
    host_a.enable_workspace(&ws_a, &db_a).expect("enable a");
    assert!(host_a.is_ipc_running());
    assert!(host_a.socket_path().exists());

    // Start second host B on the SAME base socket path.
    let host_b = SharedStateRuntime::new(base_sock.clone()).expect("host b");
    host_b.enable_workspace(&ws_b, &db_b).expect("enable b");
    assert!(host_b.is_ipc_running());
    assert!(host_b.socket_path().exists());
    assert_ne!(
        host_a.socket_path(),
        host_b.socket_path(),
        "each host instance must own an isolated socket endpoint"
    );

    // Shutdown B first: Host A's socket AND base_sock pointing to A MUST remain alive!
    host_b.shutdown();
    assert!(!host_b.is_ipc_running());
    assert!(host_a.is_ipc_running());
    assert!(
        host_a.socket_path().exists(),
        "shutting down B must not remove A's live socket"
    );
    assert!(
        base_sock.exists(),
        "shutting down B must not unlink base socket owned by live host A"
    );

    // Live RPC probe to Host A must succeed!
    let resp = send_bootstrap_request(
        host_a.socket_path(),
        &BootstrapIpcRequest::TryManagedBind {
            provider_hint: None,
        },
    )
    .expect("host A must still accept IPC requests after B shuts down");
    assert!(matches!(resp, BootstrapIpcResponse::NotManaged));

    host_a.shutdown();
    assert!(!host_a.is_ipc_running());
    assert!(!host_a.socket_path().exists());
    assert!(!base_sock.exists());
}

#[test]
fn p1_01_shutdown_first_host_keeps_second_host_alive_and_concurrent_startup_safe() {
    let tmp = tempfile::tempdir().expect("tmp");
    let base_sock = tmp.path().join("run").join("bootstrap.sock");
    let ws = WorkspaceId::parse("ws_ipc_conc").expect("ws");
    let db = tmp.path().join("ws_c").join("context.sqlite");

    // Concurrent startup of 4 hosts on the same base socket.
    let barrier = Arc::new(Barrier::new(4));
    let mut handles = Vec::new();
    for _ in 0..4 {
        let sock_c = base_sock.clone();
        let b = Arc::clone(&barrier);
        handles.push(std::thread::spawn(move || {
            let host = SharedStateRuntime::new(sock_c).expect("host");
            b.wait();
            host.ensure_ipc_started().expect("start ipc");
            assert!(host.is_ipc_running());
            host
        }));
    }
    let hosts: Vec<SharedStateRuntime> = handles
        .into_iter()
        .map(|h| h.join().expect("join"))
        .collect();

    // Shut down hosts 0, 1, 2 -> host 3 must remain live and reachable!
    for h in hosts.iter().take(3) {
        h.shutdown();
    }
    let survivor = &hosts[3];
    assert!(survivor.is_ipc_running());
    assert!(survivor.socket_path().exists());
    let resp = send_bootstrap_request(
        survivor.socket_path(),
        &BootstrapIpcRequest::TryManagedBind {
            provider_hint: None,
        },
    )
    .expect("surviving host must still serve IPC");
    assert!(matches!(resp, BootstrapIpcResponse::NotManaged));

    // Also verify enable_workspace works on surviving host.
    survivor.enable_workspace(&ws, &db).expect("enable");
    survivor.shutdown();
    assert!(!survivor.socket_path().exists());
}
