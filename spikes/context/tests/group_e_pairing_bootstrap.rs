use std::collections::BTreeSet;
use std::io::Write;
use std::os::unix::fs::symlink;
use std::os::unix::io::AsRawFd;
use std::process::{Command, Stdio};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::json;

use ct_context_spike::fixtures::{THREAD_HAND, WS_W, build_mn_mocap_store};
use ct_context_spike::mcp_server::{McpServerConfig, McpSpikeServer};
use ct_context_spike::pairing::{
    BootstrapRedeemRequest, BootstrapRegistry, ManualPairingSession, UdsBootstrapEndpoint,
    redeem_over_uds,
};
use ct_context_spike::pairing_os::{
    create_bootstrap_pipe, create_private_dir, read_and_unlink_bootstrap_file,
    write_exclusive_bootstrap_file,
};
use ct_context_spike::store::{ReadRequest, SearchQuery};
use ct_context_spike::types::{ConnectionGrant, ContextRef, ErrorCode, ProofLevel};

fn unique_temp_dir(tag: &str) -> std::path::PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("ct-spike-e-{tag}-{nanos}"))
}

#[test]
fn group_e_uds_peercred_cas_concurrent_replay_expiry_and_second_app_reject() {
    let dir = unique_temp_dir("uds");
    let reg = Arc::new(Mutex::new(BootstrapRegistry::new(1_000)));
    let my_pid = std::process::id();
    let nonce = reg
        .lock()
        .expect("lock")
        .issue("app_run_1", WS_W, "launch_01", 1, my_pid, 60_000)
        .expect("issue nonce");

    let endpoint =
        UdsBootstrapEndpoint::bind(&dir, "bootstrap.sock", Arc::clone(&reg)).expect("bind UDS");
    let sock_path = endpoint.socket_path.clone();

    // Concurrent two-client race on the same one-time nonce via barrier -> 1 accept, 1 deny, 0 false accepts.
    let srv = thread::spawn(move || {
        let r1 = endpoint.serve_one().expect("serve 1");
        let r2 = endpoint.serve_one().expect("serve 2");
        let r3 = endpoint.serve_one().expect("serve 3");
        endpoint.cleanup().expect("cleanup UDS socket");
        (r1, r2, r3)
    });

    let barrier = Arc::new(Barrier::new(2));
    let mut handles = Vec::new();
    for _ in 0..2 {
        let b = Arc::clone(&barrier);
        let p = sock_path.clone();
        let n = nonce.clone();
        handles.push(thread::spawn(move || {
            b.wait();
            redeem_over_uds(
                &p,
                &BootstrapRedeemRequest {
                    nonce: n,
                    app_run_id: "app_run_1".into(),
                    launch_id: "launch_01".into(),
                },
            )
            .expect("redeem")
        }));
    }
    let replies: Vec<_> = handles
        .into_iter()
        .map(|h| h.join().expect("join"))
        .collect();
    let accepted = replies.iter().filter(|r| r.accepted).count();
    let denied = replies
        .iter()
        .filter(|r| !r.accepted && r.error == Some(ErrorCode::Denied))
        .count();
    assert_eq!(accepted, 1, "exactly one client may redeem one-time nonce");
    assert_eq!(denied, 1, "competing replay must be denied");

    // Second app / wrong app_run_id with a fresh valid nonce must be rejected (0 false accepts).
    let nonce2 = reg
        .lock()
        .expect("lock")
        .issue("app_run_1", WS_W, "launch_02", 1, my_pid, 60_000)
        .expect("issue nonce2");
    let wrong_app = redeem_over_uds(
        &sock_path,
        &BootstrapRedeemRequest {
            nonce: nonce2,
            app_run_id: "app_run_SECOND_APP".into(),
            launch_id: "launch_02".into(),
        },
    )
    .expect("wrong app reply");
    assert!(!wrong_app.accepted);
    assert_eq!(wrong_app.error, Some(ErrorCode::Denied));

    let _ = srv.join().expect("server thread");

    // Expired nonce & wrong ancestor PID checks.
    let nonce_exp = reg
        .lock()
        .expect("lock")
        .issue("app_run_1", WS_W, "launch_03", 1, my_pid, 5_000)
        .expect("issue exp");
    reg.lock().expect("lock").advance_ms(6_000);
    let exp_res = reg.lock().expect("lock").redeem_cas(
        &BootstrapRedeemRequest {
            nonce: nonce_exp,
            app_run_id: "app_run_1".into(),
            launch_id: "launch_03".into(),
        },
        my_pid,
        ct_context_spike::pairing_os::current_uid(),
    );
    assert_eq!(exp_res.expect_err("expired").code, ErrorCode::Denied);

    let nonce_anc = reg
        .lock()
        .expect("lock")
        .issue("app_run_1", WS_W, "launch_04", 1, 999_999, 60_000)
        .expect("issue anc");
    let anc_res = reg.lock().expect("lock").redeem_cas(
        &BootstrapRedeemRequest {
            nonce: nonce_anc,
            app_run_id: "app_run_1".into(),
            launch_id: "launch_04".into(),
        },
        my_pid,
        ct_context_spike::pairing_os::current_uid(),
    );
    assert_eq!(anc_res.expect_err("wrong ancestor").code, ErrorCode::Denied);

    std::fs::remove_dir_all(&dir).expect("cleanup uds dir");
}

#[test]
fn group_e_pipe_fd_inheritance_and_nofollow_temp_file_channels() {
    // 1. Inheritable anonymous pipe FD reaches direct child cleanly.
    let (read_end, mut write_end) = create_bootstrap_pipe(true).expect("pipe");
    write_end
        .write_all(b"BOOTSTRAP_MARKER_HARMLESS_OK")
        .expect("write marker");
    drop(write_end);
    let fd_num = read_end.as_raw_fd();
    let child_out = Command::new("/bin/sh")
        .args(["-c", &format!("cat <&{fd_num}")])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .expect("run child reading inherited fd");
    drop(read_end);
    assert!(child_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&child_out.stdout),
        "BOOTSTRAP_MARKER_HARMLESS_OK"
    );

    // 2. Non-inheritable (O_CLOEXEC) pipe FD is closed across exec (simulating host closing FDs).
    let (closed_read, mut closed_write) = create_bootstrap_pipe(false).expect("cloexec pipe");
    closed_write.write_all(b"SHOULD_NOT_PASS").expect("write");
    drop(closed_write);
    let closed_fd = closed_read.as_raw_fd();
    let closed_out = Command::new("/bin/sh")
        .args(["-c", &format!("cat <&{closed_fd} 2>/dev/null")])
        .output()
        .expect("run child with cloexec fd");
    drop(closed_read);
    assert!(!closed_out.status.success());
    assert!(closed_out.stdout.is_empty());

    // 3. Exclusive 0600 O_NOFOLLOW temp file: regular read+unlink works, symlink is rejected.
    let dir = unique_temp_dir("tmpfile");
    create_private_dir(&dir).expect("private dir");
    let regular = dir.join("boot.dat");
    write_exclusive_bootstrap_file(&regular, b"TEMP_FILE_MARKER_OK").expect("write boot");
    let read_back = read_and_unlink_bootstrap_file(&regular).expect("read+unlink");
    assert_eq!(read_back, b"TEMP_FILE_MARKER_OK");
    assert!(!regular.exists(), "bootstrap temp file must be unlinked");

    let target = dir.join("real.txt");
    std::fs::write(&target, b"TARGET_SECRET").expect("write target");
    let link = dir.join("symlink_boot.dat");
    symlink(&target, &link).expect("create symlink");
    assert!(
        read_and_unlink_bootstrap_file(&link).is_err(),
        "O_NOFOLLOW must reject symlink escape"
    );
    std::fs::remove_dir_all(&dir).expect("cleanup uds dir");
}

#[test]
fn group_e_manual_pairing_fingerprint_and_unverified_single_doc_grant() {
    let mut store = build_mn_mocap_store();
    let window = ManualPairingSession::open(store.now_ms(), 60_000).expect("open pairing");
    let expected_fp = window.public_fingerprint.clone();

    let mut server = McpSpikeServer::new(
        build_mn_mocap_store(),
        McpServerConfig {
            connection_id: None,
            pairing_window: Some(window),
            ..McpServerConfig::default()
        },
    );

    let _ = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})
                .to_string(),
        )
        .expect("init");

    // Unbound + open pairing window exposes context_pair_info alongside the 3 data tools.
    let listed = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}).to_string(),
        )
        .expect("list");
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"context_pair_info"));

    // Calling context_pair_info returns ONLY public fingerprint + expiry (no workspace/thread/token/data).
    let pair = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"context_pair_info","arguments":{}}})
                .to_string(),
        )
        .expect("pair info");
    let sc = &pair["result"]["structuredContent"];
    assert_eq!(sc["fingerprint"].as_str(), Some(expected_fp.as_str()));
    assert!(sc.get("workspace_id").is_none());
    assert!(sc.get("thread_id").is_none());
    assert!(sc.get("token").is_none());

    // Closing the pairing window or binding immediately denies context_pair_info.
    let now = server.backend.store.now_ms();
    if let Some(w) = server.backend.pairing_window.as_mut() {
        assert!(w.verify_user_confirm(&expected_fp, now));
        assert!(!w.verify_user_confirm("00000000-00000000-00000000-00000000", now));
        w.close();
    }
    let closed_pair = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"context_pair_info","arguments":{}}})
                .to_string(),
        )
        .expect("closed pair");
    assert_eq!(closed_pair["result"]["isError"], true);

    // Unverified single-doc grant: allows only 1 approved ref for 1 read, denies listing or re-reading.
    let single_ref = ContextRef {
        id: "req_hand_01".into(),
        version: 1,
    };
    store.insert_grant(ConnectionGrant {
        binding_id: "bind_unverified".into(),
        workspace_id: WS_W.into(),
        thread_id: THREAD_HAND.into(),
        principal: "unverified_cli".into(),
        author_label: "User-approved unverified".into(),
        provider: None,
        instance_id: "inst_u1".into(),
        pane_generation: 1,
        connection_id: "conn_unverified".into(),
        conversation_key: None,
        proof_level: ProofLevel::SingleDocUnverified,
        binding_epoch: 1,
        policy_epoch: 1,
        can_read_list: true,
        can_read_metadata: true,
        can_read_body: true,
        can_supersede_any: false,
        writable_kinds: BTreeSet::new(),
        single_doc_ref: Some(single_ref.clone()),
        single_doc_consumed: false,
        expires_ms: store.now_ms() + 60_000,
        revoked: false,
    });

    let listed_u = store
        .search(
            "conn_unverified",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect("restricted search returns only approved ref");
    assert_eq!(listed_u.items.len(), 1);
    assert_eq!(listed_u.items[0].reference, single_ref);

    // First read succeeds and consumes the one-shot grant.
    assert!(
        store
            .read(
                "conn_unverified",
                &ReadRequest {
                    reference: single_ref.clone(),
                    bytes: None,
                    cursor: None,
                }
            )
            .is_ok()
    );
    // Second read or other ref must be denied!
    let second = store
        .read(
            "conn_unverified",
            &ReadRequest {
                reference: single_ref,
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("one-shot grant must be consumed");
    assert_eq!(second.code, ErrorCode::Denied);
}
