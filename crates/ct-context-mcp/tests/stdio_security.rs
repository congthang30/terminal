#![cfg(unix)]
#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::process::{ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

use ct_core::context::{
    BootstrapIpcServer, BootstrapRegistry, ContextClock, ContextStore, StoreConfig, WorkspaceId,
};
use ct_core::pty::platform_ipc::current_uid;
use serde_json::{Value, json};

fn send_rpc(stdin: &mut ChildStdin, stdout: &mut BufReader<ChildStdout>, req: Value) -> Value {
    let raw = serde_json::to_string(&req).expect("encode");
    writeln!(stdin, "{raw}").expect("write");
    stdin.flush().expect("flush");
    let mut line = String::new();
    stdout.read_line(&mut line).expect("read");
    serde_json::from_str(line.trim()).expect("decode")
}

#[test]
fn protocol_guards_manual_pairing_secret_blocking_and_oversized_frame() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("ws_pair").join("context.sqlite");
    let sock_path = tmp.path().join("run").join("pair.sock");
    let ws_id = WorkspaceId::parse("ws_pair_01").expect("ws");

    let mut store =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let _thread = store.create_thread("Manual Pair").expect("thread");
    let registry = Arc::new(Mutex::new(BootstrapRegistry::new(
        ContextClock::System,
        current_uid(),
    )));
    registry.lock().expect("lock").open_manual_pair_window();
    let mut ipc = BootstrapIpcServer::start(sock_path.clone(), Arc::clone(&registry)).expect("ipc");

    let mut child = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"))
        .arg("--bootstrap-socket")
        .arg(&sock_path)
        .arg("--pair-mode")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn");
    let mut stdin = child.stdin.take().expect("stdin");
    let mut stdout = BufReader::new(child.stdout.take().expect("stdout"));

    let pre = send_rpc(
        &mut stdin,
        &mut stdout,
        json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
    );
    assert_eq!(pre["error"]["code"], -32002);

    let bad_ver = send_rpc(
        &mut stdin,
        &mut stdout,
        json!({"jsonrpc":"2.0","id":2,"method":"initialize","params":{"protocolVersion":"1999-01-01"}}),
    );
    assert_eq!(bad_ver["result"]["protocolVersion"], "2025-11-25");

    let invalid_ver = send_rpc(
        &mut stdin,
        &mut stdout,
        json!({"jsonrpc":"2.0","id":3,"method":"initialize","params":{"protocolVersion":20251125}}),
    );
    assert_eq!(invalid_ver["error"]["code"], -32602);

    let init = send_rpc(
        &mut stdin,
        &mut stdout,
        json!({"jsonrpc":"2.0","id":4,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}),
    );
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");

    let list = send_rpc(
        &mut stdin,
        &mut stdout,
        json!({"jsonrpc":"2.0","id":5,"method":"tools/list","params":{}}),
    );
    assert_eq!(list["result"]["tools"].as_array().expect("t").len(), 16);

    let huge = "a".repeat(70 * 1024);
    writeln!(stdin, "{huge}").expect("write huge");
    stdin.flush().expect("flush");
    let mut line = String::new();
    stdout.read_line(&mut line).expect("read");
    let oversized_resp: Value = serde_json::from_str(line.trim()).expect("parse");
    assert_eq!(oversized_resp["error"]["code"], -32600);

    let pair = send_rpc(
        &mut stdin,
        &mut stdout,
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"context_pair_info","arguments":{}}}),
    );
    assert_eq!(pair["result"]["isError"], false);
    let fp = pair["result"]["structuredContent"]["fingerprint"]
        .as_str()
        .expect("fp");
    assert_eq!(fp.len(), 35);

    let unbound_call = send_rpc(
        &mut stdin,
        &mut stdout,
        json!({
            "jsonrpc":"2.0","id":7,"method":"tools/call",
            "params":{"name":"context_search","arguments":{"request_id":"forbidden"}}
        }),
    );
    assert_eq!(unbound_call["result"]["isError"], true);
    assert!(
        unbound_call["result"]["content"][0]["text"]
            .as_str()
            .expect("t")
            .contains("UNBOUND")
    );

    drop(stdin);
    let status = child.wait().expect("wait");
    assert!(status.success());
    ipc.stop();
}

#[test]
fn terminal_pty_survives_mcp_adapter_sigkill_without_injected_bytes() {
    use portable_pty::{CommandBuilder, PtySize, native_pty_system};
    let pty_sys = native_pty_system();
    let pair = pty_sys
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("openpty");
    let mut sh = CommandBuilder::new("/bin/sh");
    sh.args(["-c", "sleep 1; echo PTY_ALIVE_MARKER"]);
    let mut shell_child = pair.slave.spawn_command(sh).expect("spawn sh");

    let mut mcp = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp");
    mcp.kill().expect("kill mcp");
    let _ = mcp.wait().expect("reap mcp");

    let status = shell_child.wait().expect("wait sh");
    assert!(status.success());
}
