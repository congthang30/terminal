#![cfg(unix)]
#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ct_core::context::{
    AuthorizationMode, BootstrapIpcServer, BootstrapRegistry, ContextClock, ContextErrorCode,
    ProviderId, SharedStateRuntime, WorkspaceId,
};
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
    assert_eq!(res["isError"], true, "expected error, got {res}");
    let txt = res["content"][0]["text"].as_str().expect("err text");
    serde_json::from_str::<Value>(txt).expect("json")["code"]
        .as_str()
        .expect("code")
        .to_string()
}

#[test]
fn p1_02_manual_pairing_provider_attribution_enables_filtered_collaboration() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_attr").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_p1_02_attr").expect("ws");
    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");
    let tid = host
        .run_on_workspace(&ws, &db, 256, |s| s.create_thread("Hand Tracking"))
        .expect("thr")
        .id;
    host.open_pairing_window().expect("pair");

    // 1. Codex starts with zero flags -> user confirms provider = codex in Manual Pairing UI.
    let mut codex = LiveMcp::spawn(&sock, None);
    codex.initialize();
    let _ = codex.call("context_pair_info", json!({}));
    let p1 = host.list_pending_pairs().remove(0);
    assert!(p1.provider_hint.is_none());
    host.approve_pending_pair_with_policy(
        &ws,
        &db,
        &tid,
        &p1.pair_id,
        AuthorizationMode::ExplicitUserThreadWrite,
        Some(ProviderId::parse("codex").expect("codex")),
        "Codex 01".into(),
    )
    .expect("approve codex");

    // 2. Agy starts with `--provider agy` -> hint preserved even when user leaves override None.
    let mut agy = LiveMcp::spawn(&sock, Some("agy"));
    agy.initialize();
    let _ = agy.call("context_pair_info", json!({}));
    let p2 = host.list_pending_pairs().remove(0);
    assert_eq!(p2.provider_hint.as_deref(), Some("agy"));
    host.approve_pending_pair_with_policy(
        &ws,
        &db,
        &tid,
        &p2.pair_id,
        AuthorizationMode::ExplicitUserThreadWrite,
        None,
        "Agy 01".into(),
    )
    .expect("approve agy");

    // 3. Claude starts with `--provider claude`; Unknown starts with zero flags & stays Unknown.
    let mut claude = LiveMcp::spawn(&sock, Some("claude"));
    claude.initialize();
    let _ = claude.call("context_pair_info", json!({}));
    let p3 = host.list_pending_pairs().remove(0);
    host.approve_pending_pair_with_policy(
        &ws,
        &db,
        &tid,
        &p3.pair_id,
        AuthorizationMode::ExplicitUserThreadWrite,
        None,
        "Claude 01".into(),
    )
    .expect("approve claude");

    let mut unknown = LiveMcp::spawn(&sock, None);
    unknown.initialize();
    let _ = unknown.call("context_pair_info", json!({}));
    let p4 = host.list_pending_pairs().remove(0);
    let unk_rec = host
        .approve_pending_pair_with_policy(
            &ws,
            &db,
            &tid,
            &p4.pair_id,
            AuthorizationMode::ExplicitUserThreadWrite,
            None,
            "Unknown 01".into(),
        )
        .expect("approve unknown");
    assert!(
        unk_rec.provider.is_none(),
        "missing metadata must stay None"
    );

    // Step 1: Codex publishes Analysis -> Agy finds it with provider="codex", kind="analysis"!
    let pub_a = codex.call(
        "context_publish",
        json!({"kind": "analysis", "title": "Wrist Jitter", "body": "Jitter caused by raw delta."}),
    );
    assert_eq!(pub_a["isError"], false);
    let search_codex = agy.call(
        "context_search",
        json!({"kind": "analysis", "provider": "codex"}),
    );
    assert_eq!(search_codex["structuredContent"]["resolution"], "unique");
    assert_eq!(
        search_codex["structuredContent"]["items"][0]["provider"],
        "codex"
    );

    // Step 2: Agy publishes Implementation -> Claude finds it with provider="agy"!
    let pub_i = agy.call(
        "context_publish",
        json!({"kind": "implementation", "title": "OneEuro", "body": "Added smoothing filter."}),
    );
    assert_eq!(pub_i["isError"], false);
    let search_agy = claude.call(
        "context_search",
        json!({"kind": "implementation", "provider": "agy"}),
    );
    assert_eq!(search_agy["structuredContent"]["resolution"], "unique");

    // Step 3: Claude publishes Review -> Agy finds it with provider="claude"!
    let pub_r = claude.call(
        "context_publish",
        json!({"kind": "review", "title": "Review v1", "body": "Clamp dt > 0."}),
    );
    assert_eq!(pub_r["isError"], false);
    let search_claude = agy.call(
        "context_search",
        json!({"kind": "review", "provider": "claude"}),
    );
    assert_eq!(search_claude["structuredContent"]["resolution"], "unique");

    // Unknown publishes -> does NOT falsely appear under provider="codex"!
    let pub_u = unknown.call(
        "context_publish",
        json!({"kind": "analysis", "title": "Unattributed", "body": "No provider claim."}),
    );
    assert_eq!(pub_u["isError"], false);
    let search_codex_again = agy.call(
        "context_search",
        json!({"kind": "analysis", "provider": "codex"}),
    );
    assert_eq!(
        search_codex_again["structuredContent"]["items"]
            .as_array()
            .expect("arr")
            .len(),
        1
    );

    codex.close();
    agy.close();
    claude.close();
    unknown.close();
    host.shutdown();
}

#[test]
fn p1_01_multi_host_discovery_selects_sole_open_host_and_fails_closed_on_ambiguity() {
    let tmp = tempfile::tempdir().expect("tmp");
    let base_sock = tmp.path().join("run").join("bootstrap.sock");
    let db_a = tmp.path().join("ws_a").join("context.sqlite");
    let db_b = tmp.path().join("ws_b").join("context.sqlite");
    let ws_a = WorkspaceId::parse("ws_multi_a").expect("ws_a");
    let ws_b = WorkspaceId::parse("ws_multi_b").expect("ws_b");

    let host_a = SharedStateRuntime::new(base_sock.clone()).expect("host a");
    let host_b = SharedStateRuntime::new(base_sock.clone()).expect("host b");
    host_a.enable_workspace(&ws_a, &db_a).expect("en a");
    host_b.enable_workspace(&ws_b, &db_b).expect("en b");

    // Direct BootstrapIpcServer::start on a live socket must refuse with Conflict!
    let dummy_reg = std::sync::Arc::new(std::sync::Mutex::new(BootstrapRegistry::new(
        ContextClock::System,
        ct_core::pty::platform_ipc::current_uid(),
    )));
    let clash = BootstrapIpcServer::start(host_a.socket_path().to_path_buf(), dummy_reg);
    assert_eq!(
        clash.err().map(|e| e.code),
        Some(ContextErrorCode::Conflict),
        "live socket must never be unlinked by another server"
    );

    // Open pairing on BOTH A and B -> zero-flag MCP MUST fail closed (ambiguous hosts)!
    host_a.open_pairing_window().expect("open a");
    host_b.open_pairing_window().expect("open b");
    let mut mcp = LiveMcp::spawn(&base_sock, Some("codex"));
    mcp.initialize();
    assert_eq!(
        err_code(&mcp.call("context_pair_info", json!({}))),
        "DENIED"
    );

    // Close pairing on A (only B open) -> zero-flag MCP cleanly discovers & pairs with Host B!
    host_a.close_pairing_window();
    let fp = mcp.call("context_pair_info", json!({}));
    assert_eq!(fp["isError"], false, "sole open host B must pair: {fp}");
    assert_eq!(host_a.list_pending_pairs().len(), 0);
    assert_eq!(host_b.list_pending_pairs().len(), 1);

    // Shut down A -> B stays reachable and completes pairing approval!
    host_a.shutdown();
    let tid_b = host_b
        .run_on_workspace(&ws_b, &db_b, 256, |s| s.create_thread("Host B Thread"))
        .expect("tb")
        .id;
    let pending = host_b.list_pending_pairs().remove(0);
    host_b
        .approve_pending_pair_with_policy(
            &ws_b,
            &db_b,
            &tid_b,
            &pending.pair_id,
            AuthorizationMode::ExplicitUserThreadWrite,
            None,
            "Codex B".into(),
        )
        .expect("approve b");
    assert_eq!(mcp.call("context_search", json!({}))["isError"], false);

    mcp.close();
    host_b.shutdown();
}
