#![cfg(unix)]
#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

use ct_core::context::{
    AgentInstanceId, AppRunId, BootstrapGrantPayload, BootstrapIpcServer, BootstrapRegistry,
    ConnectionId, ContextClock, ContextStore, CreateGrantInput, DEFAULT_GRANT_TTL_MS, GrantScope,
    IssueBootstrapInput, PaneGeneration, ProviderId, StoreConfig, WorkspaceId,
};
use ct_core::pty::platform_ipc::{create_inheritable_secret_pipe, current_uid};
use serde_json::{Value, json};

fn send_rpc(stdin: &mut ChildStdin, stdout: &mut BufReader<ChildStdout>, req: Value) -> Value {
    let raw = serde_json::to_string(&req).expect("encode");
    writeln!(stdin, "{raw}").expect("write");
    stdin.flush().expect("flush");
    let mut line = String::new();
    stdout.read_line(&mut line).expect("read");
    serde_json::from_str(line.trim()).expect("decode")
}

fn spawn_bootstrapped(
    sock: &Path,
    app_run: &AppRunId,
    launch_id: &str,
    nonce_hex: &str,
    op_key: Option<&str>,
) -> (Child, ChildStdin, BufReader<ChildStdout>) {
    let (_guard, raw_fd) = create_inheritable_secret_pipe(nonce_hex.as_bytes()).expect("pipe");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"));
    cmd.arg("--bootstrap-socket")
        .arg(sock)
        .arg("--bootstrap-fd")
        .arg(raw_fd.to_string())
        .arg("--app-run-id")
        .arg(app_run.as_str())
        .arg("--launch-id")
        .arg(launch_id)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(k) = op_key {
        cmd.arg("--stable-op-key").arg(k);
    }
    let mut child = cmd.spawn().expect("spawn");
    drop(_guard);
    let stdin = child.stdin.take().expect("stdin");
    let stdout = BufReader::new(child.stdout.take().expect("stdout"));
    (child, stdin, stdout)
}

#[test]
fn adapter_sigkill_restart_replays_durable_sqlite_receipt_and_blocks_conflicts() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("ws_rec").join("context.sqlite");
    let sock_path = tmp.path().join("run").join("bootstrap.sock");
    let ws_id = WorkspaceId::parse("ws_recovery_01").expect("ws");
    let app_run = AppRunId::generate().expect("run");

    let mut store =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let thread = store.create_thread("Recovery").expect("thread");
    let inst = AgentInstanceId::generate().expect("inst");
    let conn = ConnectionId::generate().expect("conn");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: thread.id.clone(),
            principal: "codex-01".into(),
            instance_id: inst,
            connection_id: conn.clone(),
            conversation_key: None,
            scope: GrantScope::read_write_all(),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");

    let registry = Arc::new(Mutex::new(BootstrapRegistry::new(
        ContextClock::System,
        current_uid(),
    )));
    let payload = BootstrapGrantPayload {
        workspace_id: ws_id,
        db_path,
        thread_id: thread.id,
        grant_id: grant.id,
        principal: "codex-01".into(),
        author_label: "Codex 01".into(),
        provider: Some(ProviderId::parse("codex").expect("p")),
        connection_id: conn,
        conversation_key: None,
        pane_generation: PaneGeneration(1),
    };
    let i1 = registry
        .lock()
        .expect("lock")
        .issue(IssueBootstrapInput {
            app_run_id: app_run.clone(),
            ancestor_pid: std::process::id(),
            payload: payload.clone(),
        })
        .expect("i1");
    let i2 = registry
        .lock()
        .expect("lock")
        .issue(IssueBootstrapInput {
            app_run_id: app_run.clone(),
            ancestor_pid: std::process::id(),
            payload: payload.clone(),
        })
        .expect("i2");
    let i2b = registry
        .lock()
        .expect("lock")
        .issue(IssueBootstrapInput {
            app_run_id: app_run.clone(),
            ancestor_pid: std::process::id(),
            payload: payload.clone(),
        })
        .expect("i2b");
    let i3 = registry
        .lock()
        .expect("lock")
        .issue(IssueBootstrapInput {
            app_run_id: app_run.clone(),
            ancestor_pid: std::process::id(),
            payload,
        })
        .expect("i3");
    let mut ipc = BootstrapIpcServer::start(sock_path.clone(), Arc::clone(&registry)).expect("ipc");

    // Process 1 commits then crashes via SIGKILL (simulating lost ACK).
    let (mut c1, mut in1, mut out1) = spawn_bootstrapped(
        &sock_path,
        &app_run,
        &i1.launch_id,
        &i1.nonce_hex,
        Some("host_op_99"),
    );
    let _ = send_rpc(
        &mut in1,
        &mut out1,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
    );
    let p1 = send_rpc(
        &mut in1,
        &mut out1,
        json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"context_publish","arguments":{"kind":"analysis","body":"Durable body"}}
        }),
    );
    assert_eq!(p1["result"]["structuredContent"]["replayed"], false);
    let orig_ref = p1["result"]["structuredContent"]["ref"].clone();
    let orig_rev = p1["result"]["structuredContent"]["committed_revision"].clone();
    c1.kill().expect("sigkill");
    c1.wait().expect("wait c1");

    // Process 2 restarts with same stable key -> replays original receipt!
    let (mut c2, mut in2, mut out2) = spawn_bootstrapped(
        &sock_path,
        &app_run,
        &i2.launch_id,
        &i2.nonce_hex,
        Some("host_op_99"),
    );
    let _ = send_rpc(
        &mut in2,
        &mut out2,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
    );
    let p2 = send_rpc(
        &mut in2,
        &mut out2,
        json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"context_publish","arguments":{"kind":"analysis","body":"Durable body"}}
        }),
    );
    assert_eq!(p2["result"]["structuredContent"]["replayed"], true);
    assert_eq!(p2["result"]["structuredContent"]["ref"], orig_ref);
    assert_eq!(
        p2["result"]["structuredContent"]["committed_revision"],
        orig_rev
    );

    drop(in2);
    c2.wait().expect("wait c2");

    // Process 2b reuses the one-shot stable key with a mutated body -> CONFLICT.
    let (mut c2b, mut in2b, mut out2b) = spawn_bootstrapped(
        &sock_path,
        &app_run,
        &i2b.launch_id,
        &i2b.nonce_hex,
        Some("host_op_99"),
    );
    let _ = send_rpc(
        &mut in2b,
        &mut out2b,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
    );
    let conflict = send_rpc(
        &mut in2b,
        &mut out2b,
        json!({
            "jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"context_publish","arguments":{"kind":"analysis","body":"Mutated body"}}
        }),
    );
    assert_eq!(conflict["result"]["isError"], true);
    assert!(
        conflict["result"]["content"][0]["text"]
            .as_str()
            .expect("t")
            .contains("CONFLICT")
    );
    drop(in2b);
    c2b.wait().expect("wait c2b");

    // Process 3 without stable key -> POSSIBLE_DUPLICATE.
    let (mut c3, mut in3, mut out3) =
        spawn_bootstrapped(&sock_path, &app_run, &i3.launch_id, &i3.nonce_hex, None);
    let _ = send_rpc(
        &mut in3,
        &mut out3,
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
    );
    let dup = send_rpc(
        &mut in3,
        &mut out3,
        json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"context_publish","arguments":{"kind":"analysis","body":"Durable body"}}
        }),
    );
    assert_eq!(dup["result"]["isError"], true);
    assert!(
        dup["result"]["content"][0]["text"]
            .as_str()
            .expect("t")
            .contains("POSSIBLE_DUPLICATE")
    );
    drop(in3);
    c3.wait().expect("wait c3");
    ipc.stop();
}
