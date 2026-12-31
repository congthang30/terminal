#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ct_core::context::{AuthorizationMode, ProviderId, SharedStateRuntime, ThreadId, WorkspaceId};
use serde_json::{Value, json};

struct LiveMcp {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl LiveMcp {
    fn spawn_zero_flag(sock: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"))
            .env("CT_CONTEXT_BOOTSTRAP_SOCKET", sock)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn zero-flag ct-context-mcp");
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
    assert_eq!(res["isError"], true);
    let txt = res["content"][0]["text"].as_str().expect("err text");
    serde_json::from_str::<Value>(txt).expect("json")["code"]
        .as_str()
        .expect("code")
        .to_string()
}

fn setup_host(
    tmp: &Path,
    ws_raw: &str,
) -> (
    SharedStateRuntime,
    WorkspaceId,
    std::path::PathBuf,
    ThreadId,
) {
    let sock = tmp.join("run").join("bootstrap.sock");
    let db = tmp.join(ws_raw).join("context.sqlite");
    let ws = WorkspaceId::parse(ws_raw).expect("ws");
    let host = SharedStateRuntime::new(sock).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");
    let thr = host
        .run_on_workspace(&ws, &db, 256, |s| s.create_thread("Hand Tracking"))
        .expect("thread");
    (host, ws, db, thr.id)
}

#[test]
fn scenario_l_zero_flag_binary_pairs_via_host_publishes_and_enforces_revoke() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (host, ws, db, tid) = setup_host(tmp.path(), "ws_prod_pair");

    let mut mcp = LiveMcp::spawn_zero_flag(host.socket_path());
    mcp.initialize();
    assert_eq!(err_code(&mcp.call("context_search", json!({}))), "UNBOUND");

    host.open_pairing_window().expect("open pair");
    let fp = mcp.call("context_pair_info", json!({}))["structuredContent"]["fingerprint"]
        .as_str()
        .expect("fp")
        .to_string();
    let pending = host.list_pending_pairs();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].fingerprint, fp);
    let live = host
        .approve_pending_pair_with_policy(
            &ws,
            &db,
            &tid,
            &pending[0].pair_id,
            AuthorizationMode::ExplicitUserThreadWrite,
            Some(ProviderId::parse("codex").expect("codex")),
            "Codex 01".into(),
        )
        .expect("approve");

    let pub_res = mcp.call(
        "context_publish",
        json!({"kind": "analysis", "title": "Wrist Jitter", "body": "Thiếu OneEuro filter."}),
    );
    assert_eq!(pub_res["isError"], false);
    let read_res = mcp.call(
        "context_read",
        json!({"ref": pub_res["structuredContent"]["ref"]}),
    );
    assert!(
        read_res["structuredContent"]["body"]
            .as_str()
            .expect("b")
            .contains("OneEuro")
    );

    let gid = live.grant_id.expect("grant_id");
    assert!(host.revoke_grant(&ws, &db, &gid).expect("revoke"));
    assert_eq!(err_code(&mcp.call("context_search", json!({}))), "DENIED");
    assert_eq!(
        err_code(&mcp.call("context_task_list", json!({}))),
        "DENIED"
    );
    assert_eq!(
        err_code(&mcp.call("context_claim", json!({"action": "list"}))),
        "DENIED"
    );
    mcp.close();
    host.shutdown();
}

#[test]
fn scenario_c_shared_server_agy_fails_closed_while_isolated_managed_pane_binds() {
    let tmp = tempfile::tempdir().expect("tmp");
    let (host, ws, db, tid) = setup_host(tmp.path(), "ws_prod_agy_iso");

    // Shared-server Agy (is_isolated_server = false) must NEVER auto-bind via TryManagedBind.
    let _ = host
        .register_managed_pane(
            "pane-agy-shared".into(),
            std::process::id(),
            Some(ProviderId::parse("agy").expect("agy")),
            false,
            Some((&ws, &db, &tid, "Agy Shared".into())),
        )
        .expect("reg shared");
    let mut shared_agy = LiveMcp::spawn_zero_flag(host.socket_path());
    shared_agy.initialize();
    assert_eq!(
        err_code(&shared_agy.call("context_search", json!({}))),
        "UNBOUND"
    );
    shared_agy.close();
    host.unregister_managed_pane("pane-agy-shared");

    // Isolated Agy (--no-server, is_isolated_server = true) binds cleanly via ancestry check.
    let _ = host
        .register_managed_pane_authorized(
            "pane-agy-iso".into(),
            std::process::id(),
            Some(ProviderId::parse("agy").expect("agy")),
            true,
            Some((&ws, &db, &tid, "Agy Isolated".into())),
            AuthorizationMode::ExplicitUserThreadWrite,
            None,
        )
        .expect("reg isolated");
    let mut iso_agy = LiveMcp::spawn_zero_flag(host.socket_path());
    iso_agy.initialize();
    let res = iso_agy.call(
        "context_publish",
        json!({"kind": "analysis", "title": "Isolated", "body": "Bound via managed ancestry."}),
    );
    assert_eq!(res["isError"], false);
    iso_agy.close();
    host.shutdown();
}
