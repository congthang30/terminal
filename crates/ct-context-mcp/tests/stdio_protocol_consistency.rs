#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ct_core::context::{AuthorizationMode, ProviderId, SharedStateRuntime, WorkspaceId};
use serde_json::{Value, json};

struct LiveMcp {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl LiveMcp {
    fn spawn(sock: &Path, provider: Option<&str>) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"));
        cmd.env("CT_CONTEXT_BOOTSTRAP_SOCKET", sock)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(p) = provider {
            cmd.arg("--provider").arg(p);
        }
        let mut child = cmd.spawn().expect("spawn ct-context-mcp");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        Self {
            child,
            stdin,
            stdout,
            next_id: 1,
        }
    }

    fn rpc(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let raw = serde_json::to_string(
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}),
        )
        .expect("enc");
        writeln!(self.stdin, "{raw}").expect("write");
        self.stdin.flush().expect("flush");
        let mut line = String::new();
        self.stdout.read_line(&mut line).expect("read");
        serde_json::from_str(line.trim()).expect("dec")
    }

    fn send_notification(&mut self, method: &str) {
        let raw = serde_json::to_string(&json!({"jsonrpc": "2.0", "method": method, "params": {}}))
            .expect("enc");
        writeln!(self.stdin, "{raw}").expect("write");
        self.stdin.flush().expect("flush");
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        self.rpc("tools/call", json!({"name": name, "arguments": args}))["result"].clone()
    }

    fn close(mut self) {
        drop(self.stdin);
        assert!(self.child.wait().expect("wait").success());
    }
}

fn tool_names(list_resp: &Value) -> Vec<String> {
    list_resp["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| t["name"].as_str().expect("name").to_string())
        .collect()
}

#[test]
fn initialize_falls_back_to_latest_for_unsupported_protocol_version() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut mcp = LiveMcp::spawn(&tmp.path().join("bootstrap.sock"), None);
    let init = mcp.rpc("initialize", json!({"protocolVersion": "2026-01-01"}));
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
    mcp.send_notification("notifications/initialized");
    assert!(!tool_names(&mcp.rpc("tools/list", json!({}))).is_empty());
    mcp.close();
}

#[test]
fn initialize_uses_latest_supported_protocol_when_version_is_missing() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut mcp = LiveMcp::spawn(&tmp.path().join("bootstrap.sock"), None);
    let init = mcp.rpc("initialize", json!({}));
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");
    mcp.close();
}

#[test]
fn initialize_rejects_non_string_protocol_version_as_invalid_params() {
    let tmp = tempfile::tempdir().expect("tmp");
    let mut mcp = LiveMcp::spawn(&tmp.path().join("bootstrap.sock"), None);
    let init = mcp.rpc("initialize", json!({"protocolVersion": 20251125}));
    assert_eq!(init["error"]["code"], -32602);
    assert_eq!(mcp.rpc("tools/list", json!({}))["error"]["code"], -32002);
    mcp.close();
}

#[test]
fn p1_04_tools_catalog_is_stable_across_pairing_and_cached_host_can_invoke_collab_tools() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_proto").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_p1_04_proto").expect("ws");
    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");
    let tid = host
        .run_on_workspace(&ws, &db, 256, |s| s.create_thread("Protocol Thread"))
        .expect("thr")
        .id;

    let mut mcp = LiveMcp::spawn(&sock, Some("codex"));

    // Protocol version negotiation across supported versions + notifications/initialized + ping.
    for ver in ["2024-11-05", "2025-06-18", "2025-11-25"] {
        let init = mcp.rpc("initialize", json!({"protocolVersion": ver}));
        assert_eq!(init["result"]["protocolVersion"], ver);
        assert_eq!(
            init["result"]["capabilities"]["tools"]["listChanged"],
            false
        );
    }
    mcp.send_notification("notifications/initialized");
    assert_eq!(mcp.rpc("ping", json!({}))["result"], json!({}));

    // Snapshot tools/list BEFORE pairing (host caches this once!).
    let before = tool_names(&mcp.rpc("tools/list", json!({})));
    assert_eq!(
        before,
        vec![
            "context_search",
            "context_read",
            "context_publish",
            "context_task_list",
            "context_task_update",
            "context_claim",
            "workspace_get_state",
            "agent_list",
            "conversation_get_latest",
            "conversation_get_messages",
            "conversation_search",
            "context_get",
            "context_get_delta",
            "context_acknowledge",
            "evidence_get",
            "context_pair_info"
        ]
    );

    // Every data/collab/runtime tool MUST fail closed with UNBOUND before pairing!
    for tool in [
        "context_search",
        "context_task_list",
        "context_claim",
        "workspace_get_state",
    ] {
        let args = if tool == "context_claim" {
            json!({"action": "list"})
        } else {
            json!({})
        };
        let res = mcp.call(tool, args);
        assert_eq!(res["isError"], true);
        assert!(
            res["content"][0]["text"]
                .as_str()
                .expect("t")
                .contains("UNBOUND")
        );
    }

    // Complete manual pairing WITHOUT host ever refreshing tools/list.
    host.open_pairing_window().expect("open");
    assert_eq!(mcp.call("context_pair_info", json!({}))["isError"], false);
    let pair = host.list_pending_pairs().remove(0);
    let live = host
        .approve_pending_pair_with_policy(
            &ws,
            &db,
            &tid,
            &pair.pair_id,
            AuthorizationMode::ExplicitUserThreadWrite,
            Some(ProviderId::parse("codex").expect("codex")),
            "Codex 01".into(),
        )
        .expect("approve");

    // Host invokes collab tools from cached initial catalog -> MUST SUCCEED immediately!
    assert_eq!(mcp.call("context_task_list", json!({}))["isError"], false);
    assert_eq!(
        mcp.call("context_claim", json!({"action": "list"}))["isError"],
        false
    );
    // context_pair_info after binding returns DENIED (never leaks secrets).
    let post_pair = mcp.call("context_pair_info", json!({}));
    assert_eq!(post_pair["isError"], true);
    assert!(
        post_pair["content"][0]["text"]
            .as_str()
            .expect("t")
            .contains("DENIED")
    );

    // Verify tools/list AFTER pairing is byte-for-byte identical to BEFORE pairing!
    let after = tool_names(&mcp.rpc("tools/list", json!({})));
    assert_eq!(
        before, after,
        "tools/list must stay invariant when listChanged=false"
    );

    // Revoke -> all data/collab tools immediately return DENIED; tools/list still identical.
    host.revoke_grant(&ws, &db, &live.grant_id.expect("gid"))
        .expect("revoke");
    assert_eq!(mcp.call("context_task_list", json!({}))["isError"], true);
    let after_revoke = tool_names(&mcp.rpc("tools/list", json!({})));
    assert_eq!(before, after_revoke);

    // Unknown JSON-RPC method returns -32601, invalid JSON returns -32700.
    assert_eq!(
        mcp.rpc("unknown/method", json!({}))["error"]["code"],
        -32601
    );
    writeln!(mcp.stdin, "{{not valid json").expect("write");
    mcp.stdin.flush().expect("flush");
    let mut bad_line = String::new();
    mcp.stdout.read_line(&mut bad_line).expect("read");
    let bad_resp: Value = serde_json::from_str(bad_line.trim()).expect("dec");
    assert_eq!(bad_resp["error"]["code"], -32700);

    mcp.close();
    host.shutdown();
}
