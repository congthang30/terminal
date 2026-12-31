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

struct LiveOracle {
    dir: PathBuf,
    sock: PathBuf,
    child: Child,
}

impl LiveOracle {
    fn start(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ct-spike-xproc-{tag}-{nanos}"));
        let sock = dir.join("oracle.sock");
        let bin = env!("CARGO_BIN_EXE_ct-context-spike-mcp");
        let mut child = Command::new(bin)
            .args(["--oracle-server", sock.to_str().expect("sock utf8")])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("spawn oracle server");
        for _ in 0..80 {
            if sock.exists() && IpcOracleClient::connect(&sock).is_ok() {
                return Self { dir, sock, child };
            }
            thread::sleep(Duration::from_millis(10));
        }
        drop(child.kill());
        drop(child.wait());
        panic!("oracle server socket did not become ready");
    }

    fn admin(&self) -> IpcOracleClient {
        IpcOracleClient::connect(&self.sock).expect("connect admin")
    }

    fn stop(mut self) {
        self.admin().shutdown();
        let _ = self.child.wait().expect("wait oracle");
        std::fs::remove_dir_all(&self.dir).expect("cleanup oracle dir");
    }
}

struct AdapterProc {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl AdapterProc {
    fn spawn(sock: &Path, nonce: &str, launch: &str, extra: &[&str]) -> Self {
        let (read_end, mut write_end) = create_bootstrap_pipe(true).expect("pipe");
        write_end.write_all(nonce.as_bytes()).expect("write nonce");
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
            "app_xproc_1",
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
        let mut proc = Self {
            child,
            stdin,
            stdout,
        };
        let init = proc.rpc(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-11-25" }
        }));
        assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
        proc
    }

    fn rpc(&mut self, msg: &Value) -> Value {
        writeln!(self.stdin, "{}", serde_json::to_string(msg).expect("json")).expect("write");
        self.stdin.flush().expect("flush");
        let mut out = String::new();
        assert!(self.stdout.read_line(&mut out).expect("read") > 0);
        serde_json::from_str(out.trim()).expect("valid JSON-RPC")
    }

    fn call(&mut self, id: u64, name: &str, args: Value) -> Value {
        self.rpc(&json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }))
    }

    fn finish(self) {
        drop(self.stdin);
        let out = self.child.wait_with_output().expect("wait");
        assert!(out.status.success());
        assert!(out.stderr.is_empty());
    }
}

fn issue(
    admin: &mut IpcOracleClient,
    launch: &str,
    principal: &str,
    author: &str,
    provider: &str,
    conv: &str,
) -> String {
    admin
        .issue_bootstrap(IssueBootstrapSpec {
            app_run_id: "app_xproc_1".into(),
            workspace_id: WS_W.into(),
            thread_id: THREAD_HAND.into(),
            launch_id: launch.into(),
            principal: principal.into(),
            author_label: author.into(),
            provider: Some(provider.into()),
            instance_id: format!("inst_{launch}"),
            pane_generation: 1,
            conversation_key: Some(conv.into()),
            expected_ancestor_pid: std::process::id(),
            nonce_ttl_ms: 60_000,
            grant_ttl_ms: 3_600_000,
            writable_kinds: all_writable_kinds().into_iter().collect(),
        })
        .expect("issue nonce")
}

#[test]
fn p0_01_cross_process_codex_agy_claude_agy_full_handoff() {
    let oracle = LiveOracle::start("p0_01");
    let mut admin = oracle.admin();
    let n_c = issue(&mut admin, "l_c", "p_c", "Codex Live", "codex", "conv_c");
    let n_a = issue(&mut admin, "l_a", "p_a", "Agy Live", "agy", "conv_a");
    let n_cl = issue(
        &mut admin,
        "l_cl",
        "p_cl",
        "Claude Live",
        "claude",
        "conv_cl",
    );

    // 1. Codex OS process publishes brand-new analysis A (NOT pre-seeded).
    let mut codex = AdapterProc::spawn(&oracle.sock, &n_c, "l_c", &[]);
    let a = codex.call(
        2,
        "context_publish",
        json!({
            "kind": "analysis", "title": "XPROC_ANALYSIS_LIVE",
            "body": "Live cross-process Codex analysis: quaternion sign flip.",
            "parents": [{"id": "req_hand_01", "version": 1}]
        }),
    );
    assert_eq!(a["result"]["isError"], false);
    let a_ref = a["result"]["structuredContent"]["ref"].clone();

    // 2. Agy OS process searches & reads A, then publishes implementation I.
    let mut agy = AdapterProc::spawn(&oracle.sock, &n_a, "l_a", &[]);
    let as1 = agy.call(2, "context_search", json!({"query": "XPROC_ANALYSIS_LIVE"}));
    assert_eq!(as1["result"]["structuredContent"]["resolution"], "unique");
    assert_eq!(as1["result"]["structuredContent"]["items"][0]["ref"], a_ref);
    let ar = agy.call(3, "context_read", json!({"ref": a_ref}));
    assert!(
        ar["result"]["structuredContent"]["body"]
            .as_str()
            .unwrap_or("")
            .contains("quaternion")
    );
    let i = agy.call(
        4,
        "context_publish",
        json!({
            "kind": "implementation", "title": "XPROC_IMPL_LIVE",
            "body": "Live Agy implementation aligning quaternion hemisphere.",
            "parents": [a_ref]
        }),
    );
    assert_eq!(i["result"]["isError"], false);
    let i_ref = i["result"]["structuredContent"]["ref"].clone();

    // 3. Claude OS process reads I + parent A, publishes review V.
    let mut claude = AdapterProc::spawn(&oracle.sock, &n_cl, "l_cl", &[]);
    let cls = claude.call(
        2,
        "context_search",
        json!({"kind": "implementation", "provider": "agy"}),
    );
    assert_eq!(cls["result"]["structuredContent"]["resolution"], "unique");
    let cli = claude.call(3, "context_read", json!({"ref": i_ref}));
    assert_eq!(
        cli["result"]["structuredContent"]["meta"]["parent_refs"][0],
        a_ref
    );
    let cla = claude.call(4, "context_read", json!({"ref": a_ref}));
    assert!(
        cla["result"]["structuredContent"]["body"]
            .as_str()
            .unwrap_or("")
            .contains("quaternion")
    );
    let v = claude.call(
        5,
        "context_publish",
        json!({
            "kind": "review", "title": "XPROC_REVIEW_LIVE",
            "body": "Live Claude review: add dt==0 guard.",
            "parents": [i_ref]
        }),
    );
    assert_eq!(v["result"]["isError"], false);
    let v_ref = v["result"]["structuredContent"]["ref"].clone();

    // 4. Agy OS process reads Claude's review V pinned to I.
    let av = agy.call(
        5,
        "context_search",
        json!({"kind": "review", "provider": "claude", "related_to": i_ref}),
    );
    assert_eq!(av["result"]["structuredContent"]["resolution"], "unique");
    assert_eq!(av["result"]["structuredContent"]["items"][0]["ref"], v_ref);
    let avr = agy.call(6, "context_read", json!({"ref": v_ref}));
    assert!(
        avr["result"]["structuredContent"]["body"]
            .as_str()
            .unwrap_or("")
            .contains("dt==0 guard")
    );

    codex.finish();
    agy.finish();
    claude.finish();
    oracle.stop();
}

#[test]
fn p1_02_cross_process_lost_ack_restart_replay_conflict_and_duplicate() {
    let oracle = LiveOracle::start("p1_02");
    let mut admin = oracle.admin();
    let (base_mut, _) = admin.get_stats(WS_W).expect("stats");

    // Process 1 commits with stable key then drops ACK (lost ACK + restart).
    let n1 = issue(
        &mut admin,
        "rec_1",
        "p_rec",
        "Codex Rec",
        "codex",
        "conv_rec",
    );
    let mut p1 = AdapterProc::spawn(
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
    let n2 = issue(
        &mut admin,
        "rec_2",
        "p_rec",
        "Codex Rec",
        "codex",
        "conv_rec",
    );
    let mut p2 = AdapterProc::spawn(
        &oracle.sock,
        &n2,
        "rec_2",
        &["--op-namespace", "codex_evt", "--op-key", "evt_77"],
    );
    let rep = p2.call(
        2,
        "context_publish",
        json!({"kind": "analysis", "body": "Cross-process idempotent body"}),
    );
    assert_eq!(rep["result"]["isError"], false);
    assert_eq!(rep["result"]["structuredContent"]["replayed"], true);
    assert_eq!(
        rep["result"]["structuredContent"]["committed_revision"],
        rev1
    );
    assert_eq!(admin.get_stats(WS_W).expect("stats").0, base_mut + 1);

    // Same stable key + mutated body -> CONFLICT.
    let conf = p2.call(
        3,
        "context_publish",
        json!({"kind": "analysis", "body": "Different body"}),
    );
    assert_eq!(conf["result"]["isError"], true);
    assert!(
        conf["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("CONFLICT")
    );
    p2.finish();

    // Process 3 restarts WITHOUT stable key (lost adapter-local RAM key) -> POSSIBLE_DUPLICATE.
    let n3 = issue(
        &mut admin,
        "rec_3",
        "p_rec",
        "Codex Rec",
        "codex",
        "conv_rec",
    );
    let mut p3 = AdapterProc::spawn(&oracle.sock, &n3, "rec_3", &[]);
    let dup = p3.call(
        2,
        "context_publish",
        json!({"kind": "analysis", "body": "Cross-process idempotent body"}),
    );
    assert_eq!(dup["result"]["isError"], true);
    assert!(
        dup["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("POSSIBLE_DUPLICATE")
    );
    assert_eq!(admin.get_stats(WS_W).expect("stats").0, base_mut + 1);

    // After duplicate window elapses -> intentional repeated publish succeeds!
    admin.advance_clock_ms(300_001).expect("advance");
    let ok = p3.call(
        3,
        "context_publish",
        json!({"kind": "analysis", "body": "Cross-process idempotent body"}),
    );
    assert_eq!(ok["result"]["isError"], false);
    assert_eq!(ok["result"]["structuredContent"]["replayed"], false);
    assert_eq!(admin.get_stats(WS_W).expect("stats").0, base_mut + 2);

    p3.finish();
    oracle.stop();
}
