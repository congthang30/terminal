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

struct RecOracle {
    dir: PathBuf,
    sock: PathBuf,
    child: Child,
}

impl RecOracle {
    fn start() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ct-spike-rec-{nanos}"));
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

struct RecAdapter {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl RecAdapter {
    fn spawn(sock: &Path, nonce: &str, launch: &str, extra: &[&str]) -> Self {
        let (read_end, mut write_end) = create_bootstrap_pipe(true).expect("pipe");
        write_end.write_all(nonce.as_bytes()).expect("write");
        drop(write_end);
        let fd_str = read_end.as_raw_fd().to_string();
        let bin = env!("CARGO_BIN_EXE_ct-context-spike-mcp");
        let mut cmd = Command::new(bin);
        cmd.args([
            "--oracle-socket",
            sock.to_str().expect("sock"),
            "--bootstrap-fd",
            &fd_str,
            "--app-run-id",
            "app_rec_1",
            "--launch-id",
            launch,
        ]);
        cmd.args(extra);
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn adapter");
        drop(read_end);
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
        writeln!(self.stdin, "{}", serde_json::to_string(msg).expect("json")).expect("write");
        self.stdin.flush().expect("flush");
        let mut line = String::new();
        assert!(self.stdout.read_line(&mut line).expect("read") > 0);
        serde_json::from_str(line.trim()).expect("json")
    }

    fn publish(&mut self, id: u64, body: &str) -> Value {
        self.rpc(&json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "context_publish", "arguments": { "kind": "analysis", "body": body } }
        }))
    }

    fn finish(self) {
        drop(self.stdin);
        let out = self.child.wait_with_output().expect("wait");
        assert!(out.status.success());
        assert!(out.stderr.is_empty());
    }
}

fn issue_rec(admin: &mut IpcOracleClient, launch: &str) -> String {
    admin
        .issue_bootstrap(IssueBootstrapSpec {
            app_run_id: "app_rec_1".into(),
            workspace_id: WS_W.into(),
            thread_id: THREAD_HAND.into(),
            launch_id: launch.into(),
            principal: "p_rec".into(),
            author_label: "Codex Rec".into(),
            provider: Some("codex".into()),
            instance_id: format!("inst_{launch}"),
            pane_generation: 1,
            conversation_key: Some("conv_rec_shared".into()),
            expected_ancestor_pid: std::process::id(),
            nonce_ttl_ms: 60_000,
            grant_ttl_ms: 3_600_000,
            writable_kinds: all_writable_kinds().into_iter().collect(),
        })
        .expect("issue")
}

#[test]
fn p1_02_cross_process_lost_ack_restart_replay_conflict_and_duplicate() {
    let oracle = RecOracle::start();
    let mut admin = oracle.admin();
    let (base_mut, _) = admin.get_stats(WS_W).expect("stats");

    // Process 1 commits with stable key then drops ACK (lost ACK + restart while oracle lives).
    let n1 = issue_rec(&mut admin, "rec_1");
    let mut p1 = RecAdapter::spawn(
        &oracle.sock,
        &n1,
        "rec_1",
        &[
            "--drop-next-publish-ack",
            "--op-namespace",
            "codex_evt",
            "--op-key",
            "evt_77",
        ],
    );
    let req = json!({
        "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": "context_publish", "arguments": { "kind": "analysis", "body": "Cross-process idempotent body" } }
    });
    writeln!(p1.stdin, "{req}").expect("write");
    p1.stdin.flush().expect("flush");
    p1.finish();

    let (after_p1, rev1) = admin.get_stats(WS_W).expect("stats");
    assert_eq!(after_p1, base_mut + 1);

    // Process 2 restarts for SAME principal & conversation with SAME stable key -> replayed=true!
    let n2 = issue_rec(&mut admin, "rec_2");
    let mut p2 = RecAdapter::spawn(
        &oracle.sock,
        &n2,
        "rec_2",
        &["--op-namespace", "codex_evt", "--op-key", "evt_77"],
    );
    let rep = p2.publish(2, "Cross-process idempotent body");
    assert_eq!(rep["result"]["isError"], false);
    assert_eq!(rep["result"]["structuredContent"]["replayed"], true);
    assert_eq!(
        rep["result"]["structuredContent"]["committed_revision"],
        rev1
    );
    assert_eq!(admin.get_stats(WS_W).expect("stats").0, base_mut + 1);

    // Same stable key + mutated body -> CONFLICT.
    let conf = p2.publish(3, "Different body");
    assert_eq!(conf["result"]["isError"], true);
    assert!(
        conf["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("CONFLICT")
    );
    p2.finish();

    // Process 3 restarts WITHOUT stable key (lost adapter-local RAM key) -> POSSIBLE_DUPLICATE.
    let n3 = issue_rec(&mut admin, "rec_3");
    let mut p3 = RecAdapter::spawn(&oracle.sock, &n3, "rec_3", &[]);
    let dup = p3.publish(2, "Cross-process idempotent body");
    assert_eq!(dup["result"]["isError"], true);
    assert!(
        dup["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("POSSIBLE_DUPLICATE")
    );
    assert_eq!(admin.get_stats(WS_W).expect("stats").0, base_mut + 1);

    // After duplicate window elapses -> intentional repeated publish succeeds.
    admin.advance_clock_ms(300_001).expect("advance");
    let ok = p3.publish(3, "Cross-process idempotent body");
    assert_eq!(ok["result"]["isError"], false);
    assert_eq!(ok["result"]["structuredContent"]["replayed"], false);
    assert_eq!(admin.get_stats(WS_W).expect("stats").0, base_mut + 2);

    p3.finish();
    oracle.stop();
}
