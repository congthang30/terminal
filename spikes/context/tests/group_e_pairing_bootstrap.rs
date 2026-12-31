use std::io::Write;
use std::os::unix::fs::symlink;
use std::os::unix::io::AsRawFd;
use std::process::{Command, Stdio};
use std::sync::{Arc, Barrier, Mutex};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use ct_context_spike::fixtures::WS_W;
use ct_context_spike::pairing::{
    BootstrapRedeemRequest, BootstrapRegistry, UdsBootstrapEndpoint, redeem_over_uds,
};
use ct_context_spike::pairing_os::{
    create_bootstrap_pipe, create_private_dir, current_uid, read_and_unlink_bootstrap_file,
    write_exclusive_bootstrap_file,
};
use ct_context_spike::types::ErrorCode;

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
    assert_eq!(replies.iter().filter(|r| r.accepted).count(), 1);
    assert_eq!(
        replies
            .iter()
            .filter(|r| !r.accepted && r.error == Some(ErrorCode::Denied))
            .count(),
        1
    );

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
        current_uid(),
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
        current_uid(),
    );
    assert_eq!(anc_res.expect_err("wrong ancestor").code, ErrorCode::Denied);
    std::fs::remove_dir_all(&dir).expect("cleanup uds dir");
}

#[test]
fn group_e_pipe_fd_inheritance_and_nofollow_temp_file_channels() {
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
        .expect("child reading inherited fd");
    drop(read_end);
    assert!(child_out.status.success());
    assert_eq!(
        String::from_utf8_lossy(&child_out.stdout),
        "BOOTSTRAP_MARKER_HARMLESS_OK"
    );

    let (closed_read, mut closed_write) = create_bootstrap_pipe(false).expect("cloexec pipe");
    closed_write.write_all(b"SHOULD_NOT_PASS").expect("write");
    drop(closed_write);
    let closed_fd = closed_read.as_raw_fd();
    let closed_out = Command::new("/bin/sh")
        .args(["-c", &format!("cat <&{closed_fd} 2>/dev/null")])
        .output()
        .expect("child with cloexec fd");
    drop(closed_read);
    assert!(!closed_out.status.success());
    assert!(closed_out.stdout.is_empty());

    let dir = unique_temp_dir("tmpfile");
    create_private_dir(&dir).expect("private dir");
    let regular = dir.join("boot.dat");
    write_exclusive_bootstrap_file(&regular, b"TEMP_FILE_MARKER_OK").expect("write boot");
    assert_eq!(
        read_and_unlink_bootstrap_file(&regular).expect("read+unlink"),
        b"TEMP_FILE_MARKER_OK"
    );
    assert!(!regular.exists());

    let target = dir.join("real.txt");
    std::fs::write(&target, b"TARGET_SECRET").expect("write target");
    let link = dir.join("symlink_boot.dat");
    symlink(&target, &link).expect("create symlink");
    assert!(read_and_unlink_bootstrap_file(&link).is_err());
    std::fs::remove_dir_all(&dir).expect("cleanup tmpfile dir");
}
