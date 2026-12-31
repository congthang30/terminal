#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ContextStore, CreateGrantInput, DEFAULT_GRANT_TTL_MS,
    EntryKind, EntryRef, GrantScope, OperationIdentity, PublishInput, SharedStateRuntime,
    StoreConfig, WorkspaceId,
};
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
            .expect("spawn ct-context-mcp");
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

#[test]
fn cli_started_before_enable_can_pair_recover_after_reject_and_enforce_single_doc_and_disable() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_reg").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_review_reg").expect("ws");

    // 1. Spawn CLI BEFORE Shared Context is enabled (bootstrap.sock does not exist yet!).
    let mut mcp = LiveMcp::spawn_zero_flag(&sock);
    mcp.initialize();
    assert_eq!(err_code(&mcp.call("context_search", json!({}))), "UNBOUND");

    // 2. Now user enables Shared Context, creates a thread & entry, and opens pairing window.
    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");
    let (tid, doc_ref) = host
        .run_on_workspace(&ws, &db, 512, |s| {
            let thr = s.create_thread("SingleDoc Thread")?;
            let rec = s.publish(
                &Actor::human("User"),
                &OperationIdentity::mint_manual()?,
                PublishInput {
                    thread_id: thr.id.clone(),
                    kind: EntryKind::Analysis,
                    body: "Secret-free approved single doc body.".into(),
                    title: Some("Doc 1".into()),
                    summary: None,
                    tags: Vec::new(),
                    task_id: None,
                    parents: Vec::new(),
                    supersedes: None,
                    details: None,
                    source_turn: None,
                    audience_principals: None,
                    verification_status: None,
                    allow_duplicate_intent: false,
                },
            )?;
            Ok::<(_, EntryRef), _>((thr.id, rec.entry_ref))
        })
        .expect("setup");

    // 3. First pairing attempt is REJECTED; same live CLI must recover without restart!
    host.open_pairing_window().expect("open pair");
    let fp1 = mcp.call("context_pair_info", json!({}))["structuredContent"]["fingerprint"]
        .as_str()
        .expect("fp1")
        .to_string();
    let p1 = host.list_pending_pairs().remove(0);
    assert_eq!(p1.fingerprint, fp1);
    assert!(host.reject_pending_pair(&p1.pair_id));

    // Trigger poll cleanup via any call -> UNBOUND, then re-register fresh fingerprint!
    assert_eq!(err_code(&mcp.call("context_search", json!({}))), "UNBOUND");
    let fp2 = mcp.call("context_pair_info", json!({}))["structuredContent"]["fingerprint"]
        .as_str()
        .expect("fp2")
        .to_string();
    assert_ne!(
        fp1, fp2,
        "re-pairing after reject must mint new fingerprint"
    );

    // 4. Approve as SINGLE-DOCUMENT grant -> read once succeeds, then ALL tools & search fail!
    let p2 = host.list_pending_pairs().remove(0);
    let _ = host
        .approve_pending_pair(
            &ws,
            &db,
            &tid,
            &p2.pair_id,
            Some(doc_ref.clone()),
            "SingleDoc".into(),
        )
        .expect("approve 1-doc");

    // Single-doc grant must be blocked from thread tasks & claim release even BEFORE consumption.
    assert_eq!(
        err_code(&mcp.call("context_task_list", json!({}))),
        "DENIED"
    );
    assert_eq!(
        err_code(&mcp.call(
            "context_claim",
            json!({"action": "release", "claim_id": "clm_x"})
        )),
        "DENIED"
    );

    let read_ok = mcp.call(
        "context_read",
        json!({"ref": {"id": doc_ref.id.as_str(), "version": doc_ref.version}}),
    );
    assert_eq!(read_ok["isError"], false);

    // After consumption, BOTH context_read AND context_search must return DENIED (no search oracle!).
    assert_eq!(err_code(&mcp.call("context_search", json!({}))), "DENIED");
    assert_eq!(
        err_code(&mcp.call(
            "context_read",
            json!({"ref": {"id": doc_ref.id.as_str(), "version": doc_ref.version}})
        )),
        "DENIED"
    );
    mcp.close();

    // 5. Verify host.disable_workspace immediately revokes an already-bound live MCP process!
    let mut mcp2 = LiveMcp::spawn_zero_flag(&sock);
    mcp2.initialize();
    let _ = mcp2.call("context_pair_info", json!({}));
    let p3 = host.list_pending_pairs().remove(0);
    host.approve_pending_pair(&ws, &db, &tid, &p3.pair_id, None, "Codex Live".into())
        .expect("approve live");
    assert_eq!(mcp2.call("context_search", json!({}))["isError"], false);
    host.disable_workspace(&ws, &db).expect("disable ws");
    assert_eq!(err_code(&mcp2.call("context_search", json!({}))), "DENIED");
    mcp2.close();
    host.shutdown();
}

#[test]
fn read_only_grant_cannot_mutate_claims_and_hook_requires_conversation_binding() {
    let tmp = tempfile::tempdir().expect("tmp");
    let db = tmp.path().join("ws_ro").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_ro_check").expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("open");
    let thr = store.create_thread("RO Check").expect("thr");

    let inst = AgentInstanceId::generate().expect("inst");
    let conn = ConnectionId::generate().expect("conn");
    let ro_grant = store
        .grant_access(CreateGrantInput {
            thread_id: thr.id.clone(),
            principal: "ro-agent".into(),
            instance_id: inst,
            connection_id: conn.clone(),
            conversation_key: None,
            scope: GrantScope::read_only(),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("ro grant");
    let ro_actor = Actor::bound_agent(
        ro_grant.id,
        "ro-agent",
        "RO Agent",
        None,
        conn,
        None,
        ct_core::context::EntrySource::Tool,
    );
    assert!(
        store
            .verify_actor_thread_access(&ro_actor, &thr.id, true)
            .is_err(),
        "read-only grant must not pass write access check"
    );

    // Hook actor without conversation_key bound on the DB grant must be denied.
    let inst2 = AgentInstanceId::generate().expect("inst2");
    let conn2 = ConnectionId::generate().expect("conn2");
    let rw_unbound_conv = store
        .grant_access(CreateGrantInput {
            thread_id: thr.id.clone(),
            principal: "codex".into(),
            instance_id: inst2,
            connection_id: conn2.clone(),
            conversation_key: None,
            scope: GrantScope::read_write_all(),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("rw grant");
    let hook_actor = Actor::bound_agent(
        rw_unbound_conv.id,
        "codex",
        "Codex Hook",
        None,
        conn2,
        None,
        ct_core::context::EntrySource::Hook,
    );
    assert!(
        store
            .verify_actor_thread_access(&hook_actor, &thr.id, true)
            .is_err(),
        "EntrySource::Hook must fail closed when DB grant has conversation_key: None"
    );
}
