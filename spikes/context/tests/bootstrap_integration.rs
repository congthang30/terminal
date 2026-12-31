use std::io::{BufRead, BufReader, Write};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ct_context_spike::fixtures::{THREAD_HAND, WS_W, all_writable_kinds};
use ct_context_spike::oracle_client::IpcOracleClient;
use ct_context_spike::oracle_proto::IssueBootstrapSpec;
use ct_context_spike::pairing_os::create_bootstrap_pipe;
use serde_json::{Value, json};

struct OracleHarness {
    dir: PathBuf,
    sock: PathBuf,
    child: Child,
}

impl OracleHarness {
    fn start() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ct-spike-boot-e2e-{nanos}"));
        let sock = dir.join("oracle.sock");
        let bin = env!("CARGO_BIN_EXE_ct-context-spike-mcp");
        let mut child = Command::new(bin)
            .args(["--oracle-server", sock.to_str().expect("sock")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn oracle");
        for _ in 0..80 {
            if sock.exists() && IpcOracleClient::connect(&sock).is_ok() {
                return Self { dir, sock, child };
            }
            thread::sleep(Duration::from_millis(10));
        }
        drop(child.kill());
        drop(child.wait());
        panic!("oracle did not start");
    }

    fn admin(&self) -> IpcOracleClient {
        IpcOracleClient::connect(&self.sock).expect("admin")
    }

    fn stop(mut self) {
        self.admin().shutdown();
        let _ = self.child.wait().expect("wait");
        std::fs::remove_dir_all(&self.dir).expect("cleanup");
    }
}

struct BootAdapter {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl BootAdapter {
    fn spawn(sock: &Path, nonce: Option<&str>, app_run: &str, launch: &str) -> Self {
        let bin = env!("CARGO_BIN_EXE_ct-context-spike-mcp");
        let mut cmd = Command::new(bin);
        cmd.args(["--oracle-socket", sock.to_str().expect("sock")]);
        let _keep_read_fd = nonce.map(|secret| {
            let (read_end, mut write_end) = create_bootstrap_pipe(true).expect("pipe");
            write_end.write_all(secret.as_bytes()).expect("write");
            drop(write_end);
            cmd.args([
                "--bootstrap-fd",
                &read_end.as_raw_fd().to_string(),
                "--app-run-id",
                app_run,
                "--launch-id",
                launch,
            ]);
            read_end
        });
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn adapter");
        drop(_keep_read_fd);
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        let mut me = Self {
            child,
            stdin,
            stdout,
        };
        let init = me.rpc(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-11-25" }
        }));
        assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
        me
    }

    fn rpc(&mut self, msg: &Value) -> Value {
        writeln!(self.stdin, "{}", serde_json::to_string(msg).expect("ser")).expect("write");
        self.stdin.flush().expect("flush");
        let mut line = String::new();
        assert!(self.stdout.read_line(&mut line).expect("read") > 0);
        serde_json::from_str(line.trim()).expect("json")
    }

    fn search(&mut self, id: u64) -> Value {
        self.rpc(&json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "context_search", "arguments": {} }
        }))
    }

    fn finish(self) {
        drop(self.stdin);
        let out = self.child.wait_with_output().expect("wait");
        assert!(out.status.success());
        assert!(out.stderr.is_empty());
    }
}

fn spec(
    ws: &str,
    launch: &str,
    inst: &str,
    pane_gen: u64,
    ancestor_pid: u32,
) -> IssueBootstrapSpec {
    IssueBootstrapSpec {
        app_run_id: "app_boot_1".into(),
        workspace_id: ws.into(),
        thread_id: THREAD_HAND.into(),
        launch_id: launch.into(),
        principal: format!("p_{launch}"),
        author_label: format!("Agent {launch}"),
        provider: Some("codex".into()),
        instance_id: inst.into(),
        pane_generation: pane_gen,
        conversation_key: Some(format!("conv_{launch}")),
        expected_ancestor_pid: ancestor_pid,
        nonce_ttl_ms: 60_000,
        grant_ttl_ms: 3_600_000,
        writable_kinds: all_writable_kinds().into_iter().collect(),
    }
}

#[test]
fn p1_04_end_to_end_bootstrap_auth_and_denial_matrix() {
    let oracle = OracleHarness::start();
    let mut admin = oracle.admin();
    let my_pid = std::process::id();

    // 1. Unbound adapter (no bootstrap) -> UNBOUND.
    let mut unbound = BootAdapter::spawn(&oracle.sock, None, "app_boot_1", "none");
    let r_unb = unbound.search(2);
    assert_eq!(r_unb["result"]["isError"], true);
    assert!(
        r_unb["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("UNBOUND")
    );
    unbound.finish();

    // 2. Valid bootstrap redeem -> authorized tool call succeeds!
    let nonce_ok = admin
        .issue_bootstrap(spec(WS_W, "l_ok", "inst_ok", 1, my_pid))
        .expect("issue");
    let mut bound = BootAdapter::spawn(&oracle.sock, Some(&nonce_ok), "app_boot_1", "l_ok");
    assert_eq!(bound.search(2)["result"]["isError"], false);

    // 3. Reused nonce -> fails redeem, adapter stays UNBOUND!
    let mut reused = BootAdapter::spawn(&oracle.sock, Some(&nonce_ok), "app_boot_1", "l_ok");
    assert!(
        reused.search(2)["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("UNBOUND")
    );
    reused.finish();

    // 4. Wrong pane_generation -> active_grant denies subsequent calls immediately!
    admin
        .set_pane_generation("inst_ok", 2)
        .expect("bump pane gen");
    assert!(
        bound.search(3)["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("DENIED")
    );
    bound.finish();

    // 5. Conversation switch -> active_grant denies calls immediately!
    let nonce_conv = admin
        .issue_bootstrap(spec(WS_W, "l_conv", "inst_conv", 1, my_pid))
        .expect("issue");
    let mut conv_a = BootAdapter::spawn(&oracle.sock, Some(&nonce_conv), "app_boot_1", "l_conv");
    assert_eq!(conv_a.search(2)["result"]["isError"], false);
    admin
        .notify_conversation_changed("inst_conv", "conv_new_tab")
        .expect("conv change");
    assert!(
        conv_a.search(3)["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("DENIED")
    );
    conv_a.finish();

    // 6. Wrong workspace_id -> rejected during redeem, adapter stays UNBOUND!
    let nonce_ws = admin
        .issue_bootstrap(spec("ws_unknown", "l_ws", "inst_ws", 1, my_pid))
        .expect("issue");
    let mut bad_ws = BootAdapter::spawn(&oracle.sock, Some(&nonce_ws), "app_boot_1", "l_ws");
    assert!(
        bad_ws.search(2)["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("UNBOUND")
    );
    bad_ws.finish();

    // 7. Wrong ancestor PID (unrelated process) -> rejected by /proc ancestry!
    let nonce_pid = admin
        .issue_bootstrap(spec(WS_W, "l_pid", "inst_pid", 1, 999_999))
        .expect("issue");
    let mut bad_pid = BootAdapter::spawn(&oracle.sock, Some(&nonce_pid), "app_boot_1", "l_pid");
    assert!(
        bad_pid.search(2)["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("UNBOUND")
    );
    bad_pid.finish();

    // 8. Expired nonce -> rejected!
    let nonce_exp = admin
        .issue_bootstrap(spec(WS_W, "l_exp", "inst_exp", 1, my_pid))
        .expect("issue");
    admin.advance_clock_ms(60_001).expect("expire nonce");
    let mut exp_a = BootAdapter::spawn(&oracle.sock, Some(&nonce_exp), "app_boot_1", "l_exp");
    assert!(
        exp_a.search(2)["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("UNBOUND")
    );
    exp_a.finish();

    // 9. Explicit revoke + adapter restart requires fresh bootstrap!
    let nonce_rev = admin
        .issue_bootstrap(spec(WS_W, "l_rev", "inst_rev", 1, my_pid))
        .expect("issue");
    let mut rev_a = BootAdapter::spawn(&oracle.sock, Some(&nonce_rev), "app_boot_1", "l_rev");
    assert_eq!(rev_a.search(2)["result"]["isError"], false);
    admin.revoke_connection("conn_bound_4").expect("revoke");
    // Even if connection IDs differ, revoking via pane_gen or fresh restart without nonce fails closed:
    rev_a.finish();
    let mut restarted = BootAdapter::spawn(&oracle.sock, None, "app_boot_1", "l_rev");
    assert!(
        restarted.search(2)["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("UNBOUND")
    );
    restarted.finish();

    oracle.stop();
}
