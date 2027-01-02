#![cfg(unix)]
#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};

use ct_core::context::{
    Actor, AgentInstanceId, AppRunId, BootstrapGrantPayload, BootstrapIpcServer, BootstrapRegistry,
    ConnectionId, ContextClock, ContextStore, ConversationKey, CreateGrantInput,
    DEFAULT_GRANT_TTL_MS, EntryKind, GrantScope, IssueBootstrapInput, OperationIdentity,
    PaneGeneration, ProviderId, PublishInput, StoreConfig, ThreadId, WorkspaceId,
};
use ct_core::pty::platform_ipc::{create_inheritable_secret_pipe, current_uid};
use serde_json::{Value, json};

struct McpChild {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
}

impl McpChild {
    fn spawn_bootstrapped(
        sock: &Path,
        app_run: &AppRunId,
        launch_id: &str,
        nonce_hex: &str,
        stable_op_key: Option<&str>,
    ) -> Self {
        let (_read_guard, raw_fd) =
            create_inheritable_secret_pipe(nonce_hex.as_bytes()).expect("pipe");
        let bin = env!("CARGO_BIN_EXE_ct-context-mcp");
        let mut cmd = Command::new(bin);
        cmd.arg("--bootstrap-socket")
            .arg(sock)
            .arg("--bootstrap-fd")
            .arg(raw_fd.to_string())
            .arg("--app-run-id")
            .arg(app_run.as_str())
            .arg("--launch-id")
            .arg(launch_id)
            .arg("--inline-schema")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if let Some(key) = stable_op_key {
            cmd.arg("--stable-op-key").arg(key);
        }
        let mut child = cmd.spawn().expect("spawn ct-context-mcp");
        drop(_read_guard);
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
        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        let raw = serde_json::to_string(&req).expect("encode");
        writeln!(self.stdin, "{raw}").expect("write");
        self.stdin.flush().expect("flush");
        let mut line = String::new();
        self.stdout.read_line(&mut line).expect("read");
        serde_json::from_str(line.trim()).expect("decode")
    }

    fn initialize(&mut self) {
        let resp = self.rpc("initialize", json!({"protocolVersion": "2025-11-25"}));
        assert_eq!(resp["result"]["protocolVersion"], "2025-11-25");
    }

    fn call_tool(&mut self, name: &str, arguments: Value) -> Value {
        let resp = self.rpc("tools/call", json!({"name": name, "arguments": arguments}));
        resp["result"].clone()
    }

    fn close_cleanly(mut self) {
        drop(self.stdin);
        let status = self.child.wait().expect("wait");
        assert!(status.success());
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "test helper binding agent in SQLite + bootstrap"
)]
fn register_agent(
    store: &mut ContextStore,
    registry: &Arc<Mutex<BootstrapRegistry>>,
    ws_id: &WorkspaceId,
    db_path: &Path,
    thread_id: &ThreadId,
    app_run: &AppRunId,
    principal: &str,
    label: &str,
    provider: &str,
) -> (String, String) {
    let inst = AgentInstanceId::generate().expect("inst");
    let conn = ConnectionId::generate().expect("conn");
    let conv = ConversationKey::generate().expect("conv");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: thread_id.clone(),
            principal: principal.to_string(),
            instance_id: inst,
            connection_id: conn.clone(),
            conversation_key: Some(conv.clone()),
            scope: GrantScope::read_write_all(),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");
    let issued = registry
        .lock()
        .expect("lock")
        .issue(IssueBootstrapInput {
            app_run_id: app_run.clone(),
            ancestor_pid: std::process::id(),
            payload: BootstrapGrantPayload {
                workspace_id: ws_id.clone(),
                db_path: db_path.to_path_buf(),
                thread_id: thread_id.clone(),
                grant_id: grant.id,
                principal: principal.to_string(),
                author_label: label.to_string(),
                provider: Some(ProviderId::parse(provider).expect("prov")),
                connection_id: conn,
                conversation_key: Some(conv),
                pane_generation: PaneGeneration(1),
            },
        })
        .expect("issue");
    (issued.launch_id, issued.nonce_hex)
}

#[test]
fn multi_process_codex_agy_claude_agy_full_handoff_via_real_sqlite_and_bootstrap() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let db_path = tmp.path().join("ws_e2e").join("context.sqlite");
    let sock_path = tmp.path().join("run").join("bootstrap.sock");
    let ws_id = WorkspaceId::parse("ws_mn_mocap_e2e").expect("ws");
    let app_run = AppRunId::generate().expect("run");

    let mut store =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let thread = store.create_thread("Hand Tracking").expect("thread");
    let human = Actor::human("User");
    let req_rec = store
        .publish(
            &human,
            &OperationIdentity::mint_manual().expect("op"),
            PublishInput {
                thread_id: thread.id.clone(),
                kind: EntryKind::Requirement,
                body: "Phân tích nguyên nhân bàn tay model 3D bị giật, chưa cần sửa code.".into(),
                title: Some("Hand Jitter Requirement".into()),
                summary: None,
                tags: vec!["hand-tracking".into()],
                task_id: None,
                parents: Vec::new(),
                supersedes: None,
                details: None,
                source_turn: None,
                audience_principals: None,
                verification_status: None,
                allow_duplicate_intent: false,
            },
        )
        .expect("req");

    let registry = Arc::new(Mutex::new(BootstrapRegistry::new(
        ContextClock::System,
        current_uid(),
    )));
    let (codex_lch, codex_nonce) = register_agent(
        &mut store, &registry, &ws_id, &db_path, &thread.id, &app_run, "codex-01", "Codex 01",
        "codex",
    );
    let (agy_lch, agy_nonce) = register_agent(
        &mut store, &registry, &ws_id, &db_path, &thread.id, &app_run, "agy-01", "Agy 01", "agy",
    );
    let (claude_lch, claude_nonce) = register_agent(
        &mut store,
        &registry,
        &ws_id,
        &db_path,
        &thread.id,
        &app_run,
        "claude-01",
        "Claude 01",
        "claude",
    );
    let mut ipc = BootstrapIpcServer::start(sock_path.clone(), Arc::clone(&registry)).expect("ipc");

    // 1. Independent Codex process publishes Analysis A referencing Requirement R.
    let mut codex =
        McpChild::spawn_bootstrapped(&sock_path, &app_run, &codex_lch, &codex_nonce, None);
    codex.initialize();
    let a_res = codex.call_tool(
        "context_publish",
        json!({
            "kind": "analysis",
            "title": "Wrist Jitter Root Cause",
            "body": "Thiếu bộ lọc OneEuro cho quaternion cổ tay.",
            "parents": [{"id": req_rec.entry_ref.id.as_str(), "version": 1}]
        }),
    );
    assert_eq!(a_res["isError"], false);
    let a_ref = a_res["structuredContent"]["ref"].clone();

    // 2. Independent Agy process searches & reads Codex analysis, then publishes Implementation I.
    let mut agy = McpChild::spawn_bootstrapped(&sock_path, &app_run, &agy_lch, &agy_nonce, None);
    agy.initialize();
    let s_a = agy.call_tool(
        "context_search",
        json!({"kind": "analysis", "provider": "codex"}),
    );
    assert_eq!(s_a["structuredContent"]["resolution"], "unique");
    assert_eq!(s_a["structuredContent"]["items"][0]["ref"], a_ref);
    let r_a = agy.call_tool("context_read", json!({"ref": a_ref}));
    assert!(
        r_a["structuredContent"]["body"]
            .as_str()
            .expect("b")
            .contains("OneEuro")
    );
    let i_res = agy.call_tool(
        "context_publish",
        json!({
            "kind": "implementation",
            "title": "Add OneEuro Wrist Filter",
            "body": "Đã tích hợp OneEuro filter vào src/hand.rs.",
            "parents": [a_ref],
            "details": {
                "changes": [{"file": "src/hand.rs", "action": "modified"}],
                "tests": {"passed": 18, "failed": 0, "command": "cargo test"}
            }
        }),
    );
    assert_eq!(i_res["isError"], false);
    let i_ref = i_res["structuredContent"]["ref"].clone();

    // 3. Independent Claude process reads I + parents A & R, publishes Review V.
    let mut claude =
        McpChild::spawn_bootstrapped(&sock_path, &app_run, &claude_lch, &claude_nonce, None);
    claude.initialize();
    let r_i = claude.call_tool("context_read", json!({"ref": i_ref}));
    assert_eq!(
        r_i["structuredContent"]["meta"]["verification_status"],
        "reported"
    );
    assert_eq!(r_i["structuredContent"]["meta"]["parent_refs"][0], a_ref);
    let v_res = claude.call_tool(
        "context_publish",
        json!({
            "kind": "review",
            "title": "OneEuro NaN Edge Case",
            "body": "Cần kẹp dt > 0 để tránh NaN khi mất tracking.",
            "parents": [i_ref]
        }),
    );
    assert_eq!(v_res["isError"], false);
    let v_ref = v_res["structuredContent"]["ref"].clone();

    // 4. Independent Agy process finds exact Claude review and publishes Fix F.
    let s_v = agy.call_tool(
        "context_search",
        json!({"kind": "review", "provider": "claude", "related_to": i_ref}),
    );
    assert_eq!(s_v["structuredContent"]["resolution"], "unique");
    assert_eq!(s_v["structuredContent"]["items"][0]["ref"], v_ref);
    let f_res = agy.call_tool(
        "context_publish",
        json!({
            "kind": "fix",
            "title": "Clamp dt > 0",
            "body": "Đã kẹp dt >= 1e-4 và thêm test mất tracking.",
            "parents": [v_ref]
        }),
    );
    assert_eq!(f_res["isError"], false);
    codex.close_cleanly();
    agy.close_cleanly();
    claude.close_cleanly();
    ipc.stop();
}
