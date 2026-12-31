use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct SpawnedMcp {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl SpawnedMcp {
    fn spawn(args: &[&str]) -> Self {
        let bin = env!("CARGO_BIN_EXE_ct-context-spike-mcp");
        let mut child = Command::new(bin)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn ct-context-spike-mcp");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Self {
            child,
            stdin,
            stdout,
        }
    }

    fn send_and_recv(&mut self, msg: &Value) -> Value {
        let line = serde_json::to_string(msg).expect("serialize");
        writeln!(self.stdin, "{line}").expect("write stdin");
        self.stdin.flush().expect("flush stdin");
        let mut reply = String::new();
        assert!(self.stdout.read_line(&mut reply).expect("read stdout") > 0);
        serde_json::from_str(reply.trim()).expect("strict JSON-RPC 2.0")
    }

    fn send_raw_and_recv(&mut self, raw: &str) -> Value {
        writeln!(self.stdin, "{raw}").expect("write raw");
        self.stdin.flush().expect("flush");
        let mut reply = String::new();
        assert!(self.stdout.read_line(&mut reply).expect("read stdout") > 0);
        serde_json::from_str(reply.trim()).expect("valid JSON-RPC error")
    }

    fn finish(self) -> (i32, String) {
        drop(self.stdin);
        let output = self.child.wait_with_output().expect("wait child");
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code().unwrap_or(-1), stderr)
    }
}

#[test]
fn group_b_stdio_initialize_tools_list_validation_pagination_and_eof() {
    let mut proc = SpawnedMcp::spawn(&["--connection", "conn_codex_01", "--inline-schema"]);

    // Pre-initialize tools/list must fail with -32002.
    let pre = proc.send_and_recv(&json!({
        "jsonrpc": "2.0", "id": 0, "method": "tools/list", "params": {}
    }));
    assert_eq!(pre["error"]["code"], -32002);

    // Version mismatch must fail cleanly.
    let bad_ver = proc.send_and_recv(&json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": { "protocolVersion": "1999-01-01" }
    }));
    assert_eq!(bad_ver["error"]["code"], -32602);

    // Valid initialize handshake.
    let init = proc.send_and_recv(&json!({
        "jsonrpc": "2.0", "id": 2, "method": "initialize",
        "params": { "protocolVersion": "2025-11-25" }
    }));
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");

    // tools/list returns exactly 3 data tools in inline mode.
    let listed = proc.send_and_recv(&json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": {}
    }));
    let tools = listed["result"]["tools"].as_array().expect("tools");
    assert_eq!(tools.len(), 3);
    assert!(tools[0]["inputSchema"].get("$defs").is_none());

    // Negative schema cases: request_id, thread, author, verification_status, version 0, blank body.
    for (idx, bad_call) in [
        json!({"name": "context_publish", "arguments": {"kind": "analysis", "body": "ok", "request_id": "llm-1"}}),
        json!({"name": "context_publish", "arguments": {"kind": "analysis", "body": "ok", "thread": "other"}}),
        json!({"name": "context_publish", "arguments": {"kind": "analysis", "body": "ok", "author": "Admin"}}),
        json!({"name": "context_publish", "arguments": {"kind": "analysis", "body": "ok", "verification_status": "human"}}),
        json!({"name": "context_read", "arguments": {"ref": {"id": "req_hand_01", "version": 0}}}),
        json!({"name": "context_publish", "arguments": {"kind": "analysis", "body": "   "}}),
    ]
    .into_iter()
    .enumerate()
    {
        let resp = proc.send_and_recv(&json!({
            "jsonrpc": "2.0", "id": 10 + idx, "method": "tools/call", "params": bad_call
        }));
        assert_eq!(resp["result"]["isError"], true);
        assert!(resp["result"].get("structuredContent").is_none());
        assert!(resp["result"]["content"][0]["text"].as_str().unwrap_or("").contains("INVALID"));
    }

    // Malformed JSON-RPC frame & unknown method.
    assert_eq!(proc.send_raw_and_recv("{not-json")["error"]["code"], -32700);
    assert_eq!(
        proc.send_and_recv(
            &json!({"jsonrpc": "2.0", "id": 99, "method": "unknown/method", "params": {}})
        )["error"]["code"],
        -32601
    );

    // UTF-8 Vietnamese pagination + STALE_CURSOR on revision advance.
    let vn_body =
        "Phân tích bàn tay 3D: tiếng Việt có dấu cần cắt đúng biên ký tự UTF-8. ".repeat(6);
    let pub_resp = proc.send_and_recv(&json!({
        "jsonrpc": "2.0", "id": 20, "method": "tools/call",
        "params": { "name": "context_publish", "arguments": { "kind": "analysis", "body": vn_body, "title": "Tiếng Việt UTF-8" } }
    }));
    let created_ref = pub_resp["result"]["structuredContent"]["ref"].clone();
    let p1 = proc.send_and_recv(&json!({
        "jsonrpc": "2.0", "id": 21, "method": "tools/call",
        "params": { "name": "context_read", "arguments": { "ref": created_ref, "bytes": 128 } }
    }));
    let cursor = p1["result"]["structuredContent"]["next"]
        .as_str()
        .expect("cursor")
        .to_string();
    let _ = proc.send_and_recv(&json!({
        "jsonrpc": "2.0", "id": 22, "method": "tools/call",
        "params": { "name": "context_publish", "arguments": { "kind": "decision", "body": "Bump revision" } }
    }));
    let stale_p2 = proc.send_and_recv(&json!({
        "jsonrpc": "2.0", "id": 23, "method": "tools/call",
        "params": { "name": "context_read", "arguments": { "ref": created_ref, "bytes": 128, "cursor": cursor } }
    }));
    assert!(
        stale_p2["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("STALE_CURSOR")
    );

    let (code, stderr) = proc.finish();
    assert_eq!(code, 0);
    assert!(stderr.is_empty());
}
