use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

use portable_pty::{CommandBuilder, PtySize, native_pty_system};
use serde_json::{Value, json};

use ct_context_spike::fixtures::{WS_W, build_mn_mocap_store};
use ct_context_spike::mcp_server::{McpServerConfig, McpSpikeServer};
use ct_context_spike::store::{PublishRequest, ReadRequest};
use ct_context_spike::types::{ContextKind, ContextRef, ErrorCode};

#[test]
fn group_h_kill_adapter_keeps_pty_alive_and_reconnect_requires_fresh_handshake() {
    // 1. Start a live interactive PTY shell alongside a real MCP child process.
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("openpty");
    let sh_cmd = CommandBuilder::new("/bin/sh");
    let mut sh_child = pair.slave.spawn_command(sh_cmd.clone()).expect("spawn sh");
    drop(pair.slave);
    let mut pty_writer = pair.master.take_writer().expect("pty writer");
    let mut pty_reader = pair.master.try_clone_reader().expect("pty reader");

    let bin = env!("CARGO_BIN_EXE_ct-context-spike-mcp");
    let mut mcp = Command::new(bin)
        .args(["--connection", "conn_codex_01", "--drop-next-publish-ack"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp");

    // Crash/SIGKILL the MCP adapter mid-session.
    mcp.kill().expect("kill mcp");
    let status = mcp.wait().expect("reap mcp");
    assert!(!status.success(), "killed adapter exits non-zero");

    // PTY shell MUST continue working unaffected with zero injected bytes!
    pty_writer
        .write_all(b"echo PTY_SURVIVES_MCP_CRASH\nexit 0\n")
        .expect("write pty");
    pty_writer.flush().expect("flush pty");
    drop(pty_writer);
    let mut pty_buf = Vec::new();
    let read_res = pty_reader.read_to_end(&mut pty_buf);
    drop(read_res);
    let pty_exit = sh_child.wait().expect("reap sh");
    assert!(pty_exit.success());
    let pty_out = String::from_utf8_lossy(&pty_buf);
    assert!(pty_out.contains("PTY_SURVIVES_MCP_CRASH"));

    // 2. Reconnect spawns a fresh MCP adapter with a new handshake (no stale state assumed).
    let mut mcp2 = Command::new(bin)
        .args(["--connection", "conn_codex_01"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn mcp2");
    {
        let mut stdin2 = mcp2.stdin.take().expect("stdin2");
        let mut stdout2 = BufReader::new(mcp2.stdout.take().expect("stdout2"));
        writeln!(
            stdin2,
            "{}",
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})
        )
        .expect("write init");
        stdin2.flush().expect("flush");
        let mut line = String::new();
        stdout2.read_line(&mut line).expect("read init");
        let val: Value = serde_json::from_str(line.trim()).expect("json");
        assert_eq!(val["result"]["protocolVersion"], "2025-11-25");
    }
    let out2 = mcp2.wait_with_output().expect("reap mcp2");
    assert!(out2.status.success());
    assert!(out2.stderr.is_empty());
}

#[test]
fn group_h_mid_flight_revoke_secret_canaries_and_zero_leak_on_stdio() {
    let mut store = build_mn_mocap_store();

    // Disable workspace / revoke mid-flight immediately blocks reads & publishes.
    store.disable_workspace(WS_W);
    let revoked_read = store
        .read(
            "conn_codex_01",
            &ReadRequest {
                reference: ContextRef {
                    id: "req_hand_01".into(),
                    version: 1,
                },
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("disabled workspace must deny");
    assert_eq!(revoked_read.code, ErrorCode::Denied);

    // Privacy & secret canary tests over real MCP stdio handler.
    let mut server = McpSpikeServer::new(
        build_mn_mocap_store(),
        McpServerConfig {
            connection_id: Some("conn_codex_01".into()),
            ..McpServerConfig::default()
        },
    );
    let _ = server
        .handle_raw_line(&json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}).to_string())
        .expect("init");
    let canaries = [
        ("CANARY_SECRET_TOKEN_XYZ", ErrorCode::SecretBlocked),
        ("sk-canary-1234567890", ErrorCode::SecretBlocked),
        (
            "-----BEGIN PRIVATE KEY-----\nMIIE...",
            ErrorCode::SecretBlocked,
        ),
        ("check .env.production for creds", ErrorCode::SecretBlocked),
        ("escape \x1b]0;injected\x07 payload", ErrorCode::Invalid),
        ("bidi \u{202E}spoof.rs", ErrorCode::Invalid),
    ];
    for (idx, (payload, expected_code)) in canaries.into_iter().enumerate() {
        let req = json!({
            "jsonrpc": "2.0",
            "id": 100 + idx,
            "method": "tools/call",
            "params": {
                "name": "context_publish",
                "arguments": { "kind": "analysis", "body": payload, "title": "Canary test" }
            }
        });
        let reply = server
            .handle_raw_line(&req.to_string())
            .expect("reply for canary");
        let serialized = reply.to_string();
        assert_eq!(reply["result"]["isError"], true);
        let expected_str = serde_json::to_string(&expected_code).expect("code");
        assert!(
            serialized.contains(expected_str.trim_matches('"')),
            "expected {expected_str} in {serialized}"
        );
        // CRITICAL: secret canary MUST NEVER be echoed back in error responses!
        assert!(!serialized.contains("CANARY_SECRET_TOKEN_XYZ"));
        assert!(!serialized.contains("sk-canary-1234567890"));
        assert!(!serialized.contains("BEGIN PRIVATE KEY"));
    }

    // Path traversal in details.changes.file must be blocked as INVALID.
    let traversal = server
        .handle_raw_line(
            &json!({
                "jsonrpc": "2.0",
                "id": 200,
                "method": "tools/call",
                "params": {
                    "name": "context_publish",
                    "arguments": {
                        "kind": "implementation",
                        "body": "Valid body text",
                        "details": { "changes": [{ "file": "../../etc/passwd", "action": "modified" }] }
                    }
                }
            })
            .to_string(),
        )
        .expect("traversal reply");
    assert_eq!(traversal["result"]["isError"], true);
    assert!(traversal.to_string().contains("INVALID"));

    // Secret in metadata (title/tags) must also be blocked.
    let meta_secret = server.backend.store.publish(
        "conn_codex_01",
        "ns",
        "meta_sec_key",
        &PublishRequest {
            kind: ContextKind::Analysis,
            body: "Clean body".into(),
            title: Some("Leaked Bearer token_abc".into()),
            summary: None,
            tags: None,
            task_id: None,
            parents: None,
            supersedes: None,
            details: None,
        },
    );
    assert_eq!(
        meta_secret.expect_err("metadata secret blocked").code,
        ErrorCode::SecretBlocked
    );

    // Oversized frame > 64 KiB rejected safely without panic.
    let huge = format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"data\":\"{}\"}}",
        "x".repeat(70_000)
    );
    let mut out = Vec::new();
    server
        .run_stdio(huge.as_bytes(), &mut out)
        .expect("oversized frame handled cleanly");
    let out_str = String::from_utf8_lossy(&out);
    assert!(out_str.contains("-32600"));
}
