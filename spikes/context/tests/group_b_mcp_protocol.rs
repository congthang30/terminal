use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

use ct_context_spike::fixtures::build_mn_mocap_store;
use ct_context_spike::mcp_server::{McpServerConfig, McpSpikeServer};
use ct_context_spike::schema::{DescriptionVariant, SchemaMode};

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
        let n = self.stdout.read_line(&mut reply).expect("read stdout");
        assert!(n > 0, "unexpected EOF on MCP stdout");
        serde_json::from_str(reply.trim()).expect("stdout line must be strict JSON-RPC 2.0")
    }

    fn send_raw_and_recv(&mut self, raw: &str) -> Value {
        writeln!(self.stdin, "{raw}").expect("write raw");
        self.stdin.flush().expect("flush");
        let mut reply = String::new();
        let n = self.stdout.read_line(&mut reply).expect("read stdout");
        assert!(n > 0);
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

    // Verify tools/list before initialize is rejected with -32002 (P2 MCP init lifecycle).
    let pre_init = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 0,
        "method": "tools/list",
        "params": {}
    }));
    assert_eq!(pre_init["error"]["code"], -32002);

    // Version mismatch must fail cleanly.
    let bad_ver = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "initialize",
        "params": { "protocolVersion": "1999-01-01" }
    }));
    assert_eq!(bad_ver["error"]["code"], -32602);

    // Valid initialize handshake.
    let init = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "initialize",
        "params": { "protocolVersion": "2025-11-25" }
    }));
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");

    // tools/list returns exactly 3 data tools in inline mode.
    let listed = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/list",
        "params": {}
    }));
    let tools = listed["result"]["tools"].as_array().expect("tools array");
    assert_eq!(tools.len(), 3);
    assert!(tools[0]["inputSchema"].get("$defs").is_none());

    // Negative schema cases: request_id, thread, author, verification_status, version 0, empty body.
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
            "jsonrpc": "2.0",
            "id": 10 + idx,
            "method": "tools/call",
            "params": bad_call
        }));
        assert_eq!(resp["result"]["isError"], true);
        assert!(resp["result"].get("structuredContent").is_none());
        let err_txt = resp["result"]["content"][0]["text"].as_str().unwrap_or("");
        assert!(err_txt.contains("INVALID"), "expected INVALID, got {err_txt}");
    }

    // Malformed JSON-RPC frame & unknown method.
    let parse_err = proc.send_raw_and_recv("{not-json");
    assert_eq!(parse_err["error"]["code"], -32700);
    let meth_err = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 99,
        "method": "unknown/method",
        "params": {}
    }));
    assert_eq!(meth_err["error"]["code"], -32601);

    // UTF-8 Vietnamese pagination over real stdio.
    let vn_body =
        "Phân tích bàn tay 3D: tiếng Việt có dấu cần cắt đúng biên ký tự UTF-8. ".repeat(6);
    let pub_resp = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 20,
        "method": "tools/call",
        "params": {
            "name": "context_publish",
            "arguments": { "kind": "analysis", "body": vn_body, "title": "Tiếng Việt UTF-8" }
        }
    }));
    assert_eq!(pub_resp["result"]["isError"], false);
    let created_ref = pub_resp["result"]["structuredContent"]["ref"].clone();

    let p1 = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 21,
        "method": "tools/call",
        "params": { "name": "context_read", "arguments": { "ref": created_ref, "bytes": 128 } }
    }));
    assert_eq!(p1["result"]["structuredContent"]["truncated"], true);
    let cursor = p1["result"]["structuredContent"]["next"]
        .as_str()
        .expect("next cursor")
        .to_string();

    // Advance workspace revision via another publish -> cursor becomes STALE_CURSOR.
    let _ = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 22,
        "method": "tools/call",
        "params": { "name": "context_publish", "arguments": { "kind": "decision", "body": "Bump revision" } }
    }));
    let stale_p2 = proc.send_and_recv(&json!({
        "jsonrpc": "2.0",
        "id": 23,
        "method": "tools/call",
        "params": { "name": "context_read", "arguments": { "ref": created_ref, "bytes": 128, "cursor": cursor } }
    }));
    assert_eq!(stale_p2["result"]["isError"], true);
    assert!(
        stale_p2["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("STALE_CURSOR")
    );

    let (code, stderr) = proc.finish();
    assert_eq!(code, 0, "clean EOF exit expected");
    assert!(stderr.is_empty(), "stderr must stay clean, got: {stderr}");
}

#[test]
fn group_b_lost_ack_replay_conflict_possible_duplicate_and_supersede_cas() {
    let mut server = McpSpikeServer::new(
        build_mn_mocap_store(),
        McpServerConfig {
            connection_id: Some("conn_codex_01".into()),
            variant: DescriptionVariant::B,
            schema_mode: SchemaMode::DefsRef,
            pairing_window: None,
            drop_next_publish_ack: true,
            override_op_namespace: Some("codex_hook".into()),
            override_op_key: Some("stable_evt_42".into()),
        },
    );
    let base_mutations = server.backend.store.mutation_count;
    let init = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})
                .to_string(),
        )
        .expect("init");
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");

    // 1. Commit succeeds, ACK is dropped (simulating lost ACK on stdio).
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": {
            "name": "context_publish",
            "arguments": { "kind": "analysis", "body": "Lost ACK body" }
        }
    });
    assert!(server.handle_raw_line(&req.to_string()).is_none());
    assert_eq!(server.backend.store.mutation_count, base_mutations + 1);

    // 2. Retry with same stable key + same digest -> replayed=true, 0 extra mutations.
    let replay = server
        .handle_raw_line(&req.to_string())
        .expect("replay reply");
    assert_eq!(replay["result"]["isError"], false);
    assert_eq!(replay["result"]["structuredContent"]["replayed"], true);
    assert_eq!(server.backend.store.mutation_count, base_mutations + 1);
    let first_ref = replay["result"]["structuredContent"]["ref"].clone();

    // 3. Same stable key + different digest -> CONFLICT.
    let conflict_req = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "context_publish",
            "arguments": { "kind": "analysis", "body": "Mutated body with same key" }
        }
    });
    let conflict = server
        .handle_raw_line(&conflict_req.to_string())
        .expect("conflict");
    assert_eq!(conflict["result"]["isError"], true);
    assert!(
        conflict["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("CONFLICT")
    );

    // 4. Different key + identical digest within 5 min -> POSSIBLE_DUPLICATE.
    server.config.override_op_key = Some("different_key_99".into());
    let dup = server.handle_raw_line(&req.to_string()).expect("dup reply");
    assert_eq!(dup["result"]["isError"], true);
    assert!(
        dup["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("POSSIBLE_DUPLICATE")
    );
    assert_eq!(server.backend.store.mutation_count, base_mutations + 1);

    // 5. Supersede CAS: first succeeds (v1->v2), second targeting v1 fails with STALE_VERSION.
    server.config.override_op_key = Some("sup_key_1".into());
    let sup1 = server
        .handle_raw_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "context_publish",
                    "arguments": { "kind": "analysis", "body": "Updated v2", "supersedes": first_ref }
                }
            })
            .to_string(),
        )
        .expect("sup1");
    assert_eq!(sup1["result"]["isError"], false);
    assert_eq!(sup1["result"]["structuredContent"]["ref"]["version"], 2);

    server.config.override_op_key = Some("sup_key_2".into());
    let sup2 = server
        .handle_raw_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "context_publish",
                    "arguments": { "kind": "analysis", "body": "Competing v2", "supersedes": first_ref }
                }
            })
            .to_string(),
        )
        .expect("sup2");
    assert_eq!(sup2["result"]["isError"], true);
    assert!(
        sup2["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("STALE_VERSION")
    );
}
