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

    fn initialize(&mut self) {
        let r = self.rpc("initialize", json!({"protocolVersion": "2025-11-25"}));
        assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
    }

    fn call(&mut self, name: &str, args: Value) -> Value {
        self.rpc("tools/call", json!({"name": name, "arguments": args}))["result"].clone()
    }

    fn close(mut self) {
        drop(self.stdin);
        assert!(self.child.wait().expect("wait").success());
    }
}

fn err_code(res: &Value) -> String {
    assert_eq!(res["isError"], true, "expected error response, got {res}");
    let txt = res["content"][0]["text"].as_str().expect("err text");
    serde_json::from_str::<Value>(txt).expect("json")["code"]
        .as_str()
        .expect("code")
        .to_string()
}

fn reg_pane(
    host: &SharedStateRuntime,
    pane: &str,
    prov: &str,
    ws: &WorkspaceId,
    db: &Path,
    tid: &ct_core::context::ThreadId,
    label: &str,
) {
    let _ = host
        .register_managed_pane_authorized(
            pane.into(),
            std::process::id(),
            Some(ProviderId::parse(prov).expect("prov")),
            true,
            Some((ws, db, tid, label.into())),
            AuthorizationMode::ExplicitUserThreadWrite,
            None,
        )
        .expect("register managed pane");
}

#[test]
fn p0_01_replaced_managed_pane_grants_are_revoked_immediately_and_on_unregister() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_p0_01").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_p0_01_rebind").expect("ws");
    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");

    let (tid_a, tid_b, tid_c) = host
        .run_on_workspace(&ws, &db, 512, |s| {
            let a = s.create_thread("Thread A")?;
            let b = s.create_thread("Thread B")?;
            let c = s.create_thread("Thread C")?;
            Ok((a.id, b.id, c.id))
        })
        .expect("threads");

    // 1. Bind pane-1 to Thread A -> spawn real MCP process A -> publish entry in A.
    reg_pane(&host, "pane-1", "codex", &ws, &db, &tid_a, "Codex 01");
    let mut mcp_a = LiveMcp::spawn(&sock, Some("codex"));
    mcp_a.initialize();
    let pub_a = mcp_a.call(
        "context_publish",
        json!({"kind": "analysis", "title": "Entry A", "body": "Analysis on thread A."}),
    );
    assert_eq!(pub_a["isError"], false, "publish A must succeed: {pub_a}");
    let ref_a = pub_a["structuredContent"]["ref"].clone();

    // 2. Rebind SAME pane-1 to Thread B while process A stays alive.
    reg_pane(&host, "pane-1", "codex", &ws, &db, &tid_b, "Codex 01");

    // INVARIANT 1: Process A's replaced grant MUST immediately be DENIED across all tools!
    assert_eq!(
        err_code(&mcp_a.call("context_search", json!({}))),
        "DENIED",
        "old grant A search must be DENIED immediately after rebind to B"
    );
    assert_eq!(
        err_code(&mcp_a.call("context_read", json!({"ref": ref_a}))),
        "DENIED",
        "old grant A read must be DENIED immediately after rebind to B"
    );
    assert_eq!(
        err_code(&mcp_a.call(
            "context_publish",
            json!({"kind": "analysis", "body": "stale write A"})
        )),
        "DENIED",
        "old grant A publish must be DENIED immediately after rebind to B"
    );
    assert_eq!(
        err_code(&mcp_a.call("context_task_list", json!({}))),
        "DENIED"
    );
    assert_eq!(
        err_code(&mcp_a.call("context_claim", json!({"action": "list"}))),
        "DENIED"
    );

    // 3. Spawn real MCP process B -> binds to Thread B -> publish succeeds.
    let mut mcp_b = LiveMcp::spawn(&sock, Some("codex"));
    mcp_b.initialize();
    let pub_b = mcp_b.call(
        "context_publish",
        json!({"kind": "analysis", "title": "Entry B", "body": "Analysis on thread B."}),
    );
    assert_eq!(pub_b["isError"], false, "publish B must succeed: {pub_b}");

    // 4. Rebind A -> B -> C (with different provider claude) -> B must be DENIED, C works.
    reg_pane(&host, "pane-1", "claude", &ws, &db, &tid_c, "Claude 01");
    assert_eq!(
        err_code(&mcp_b.call("context_search", json!({}))),
        "DENIED",
        "grant B must be DENIED after rebind to C"
    );
    let mut mcp_c = LiveMcp::spawn(&sock, Some("claude"));
    mcp_c.initialize();
    assert_eq!(mcp_c.call("context_search", json!({}))["isError"], false);

    // 5. Rebind back to A (A -> B -> C -> A), then unregister pane-1 -> ALL must be DENIED.
    reg_pane(&host, "pane-1", "codex", &ws, &db, &tid_a, "Codex 01");
    assert_eq!(err_code(&mcp_c.call("context_search", json!({}))), "DENIED");
    let mut mcp_a2 = LiveMcp::spawn(&sock, Some("codex"));
    mcp_a2.initialize();
    assert_eq!(mcp_a2.call("context_search", json!({}))["isError"], false);

    host.unregister_managed_pane("pane-1");
    assert_eq!(err_code(&mcp_a.call("context_search", json!({}))), "DENIED");
    assert_eq!(err_code(&mcp_b.call("context_search", json!({}))), "DENIED");
    assert_eq!(err_code(&mcp_c.call("context_search", json!({}))), "DENIED");
    assert_eq!(
        err_code(&mcp_a2.call("context_search", json!({}))),
        "DENIED"
    );

    // Active grants in SQLite for this workspace must be ZERO!
    let remaining = host
        .run_on_workspace(&ws, &db, 256, |s| s.list_active_grants())
        .expect("list grants");
    assert!(
        remaining.is_empty(),
        "no orphan grants may remain after rebind + unregister, found: {}",
        remaining.len()
    );

    mcp_a.close();
    mcp_b.close();
    mcp_c.close();
    mcp_a2.close();
    host.shutdown();
}

#[test]
fn p0_01_old_cursor_receipt_and_post_exit_descendant_fail_closed() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_p0_01_extra").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_p0_01_extra").expect("ws");
    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");

    let (tid_a, tid_b) = host
        .run_on_workspace(&ws, &db, 512, |s| {
            let a = s.create_thread("Thread Alpha")?;
            let b = s.create_thread("Thread Beta")?;
            Ok((a.id, b.id))
        })
        .expect("threads");

    reg_pane(&host, "pane-cursor", "codex", &ws, &db, &tid_a, "Codex 01");

    let mut mcp1 = LiveMcp::spawn(&sock, Some("codex"));
    mcp1.initialize();
    let long_body = "Long analysis segment. ".repeat(400);
    let pub_res = mcp1.call(
        "context_publish",
        json!({"kind": "analysis", "title": "Long Doc", "body": long_body}),
    );
    assert_eq!(pub_res["isError"], false);
    let eref = pub_res["structuredContent"]["ref"].clone();

    // Read page 1 to obtain a valid read cursor.
    let page1 = mcp1.call("context_read", json!({"ref": eref, "bytes": 512}));
    assert_eq!(page1["structuredContent"]["truncated"], true);
    let cursor = page1["structuredContent"]["next"]
        .as_str()
        .expect("cursor")
        .to_string();

    // Rebind pane -> old cursor MUST fail with DENIED!
    reg_pane(&host, "pane-cursor", "codex", &ws, &db, &tid_b, "Codex 01");
    assert_eq!(
        err_code(&mcp1.call(
            "context_read",
            json!({"ref": eref, "bytes": 512, "cursor": cursor})
        )),
        "DENIED",
        "old read cursor must fail closed after grant replacement"
    );
    mcp1.close();

    // Single-claim post-exit check: bind mcp2 to gen 2, then EXIT mcp2; a new descendant mcp3
    // spawned from the SAME shell PID must NOT inherit gen 2's grant after mcp2 exits!
    let mut mcp2 = LiveMcp::spawn(&sock, Some("codex"));
    mcp2.initialize();
    assert_eq!(mcp2.call("context_search", json!({}))["isError"], false);
    mcp2.close();

    let mut mcp3 = LiveMcp::spawn(&sock, Some("codex"));
    mcp3.initialize();
    assert_eq!(
        err_code(&mcp3.call("context_search", json!({}))),
        "UNBOUND",
        "new descendant after prior adapter exit must not inherit previous launch generation grant"
    );
    mcp3.close();

    // Workspace disable after multiple rebinds leaves zero active grants.
    host.disable_workspace(&ws, &db).expect("disable");
    let remaining = host
        .run_on_workspace(&ws, &db, 256, |s| s.list_active_grants())
        .expect("grants");
    assert!(remaining.is_empty());
    host.shutdown();
}
