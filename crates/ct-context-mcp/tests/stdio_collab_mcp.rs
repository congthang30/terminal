#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ct_core::context::{
    Actor, AuthorizationMode, CreateTaskInput, DEFAULT_TASK_OFFER_TTL_MS, EntryKind,
    OperationIdentity, ProviderId, PublishInput, SharedStateRuntime, TaskPriority, TaskStatus,
    ThreadId, WorkspaceId,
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

fn dispatch_sample_task(
    host: &SharedStateRuntime,
    ws: &WorkspaceId,
    db: &Path,
    tid: &ThreadId,
) -> ct_core::context::AgentTask {
    let tid_c = tid.clone();
    host.run_on_workspace(ws, db, 512, move |s| {
        let req = s.publish(
            &Actor::human("User"),
            &OperationIdentity::mint_manual()?,
            PublishInput {
                thread_id: tid_c.clone(),
                kind: EntryKind::Requirement,
                body: "Fix wrist jitter in src/hand.rs".into(),
                title: Some("Req".into()),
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
        let draft = s.create_task_draft(CreateTaskInput {
            thread_id: tid_c,
            parent_task_id: None,
            dedupe_key: None,
            source_principal: "human-ui".into(),
            target_principal: "agy:pane-agy-01".into(),
            target_instance: None,
            description: "Implement OneEuro filter".into(),
            priority: TaskPriority::High,
            context_refs: vec![req.entry_ref],
            artifact_refs: Vec::new(),
            expected_output: None,
            acceptance_criteria: None,
            offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
        })?;
        s.dispatch_task(&Actor::human("User"), &draft.id, draft.revision)
    })
    .expect("dispatch task")
}

#[test]
fn scenarios_i_j_mcp_handoff_lifecycle_and_two_agent_advisory_claims() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_ij").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_prod_ij").expect("ws");
    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");
    let tid = host
        .run_on_workspace(&ws, &db, 256, |s| s.create_thread("Hand Tracking"))
        .expect("thread")
        .id;

    let _ = host
        .register_managed_pane_authorized(
            "pane-agy-01".into(),
            std::process::id(),
            Some(ProviderId::parse("agy").expect("agy")),
            true,
            Some((&ws, &db, &tid, "Agy 01".into())),
            AuthorizationMode::ExplicitUserThreadWrite,
            None,
        )
        .expect("reg managed");
    let mut agy = LiveMcp::spawn_zero_flag(&sock);
    agy.initialize();
    let task = dispatch_sample_task(&host, &ws, &db, &tid);

    let list = agy.call("context_task_list", json!({"only_mine": true}));
    assert_eq!(list["structuredContent"]["tasks"][0]["id"], task.id);
    let f1 = agy.call(
        "context_task_update",
        json!({"action": "accept", "task_id": task.id, "expected_revision": task.revision}),
    )["structuredContent"]["task"]["active_fencing_token"]
        .as_i64()
        .expect("f1");
    let started = agy.call(
        "context_task_update",
        json!({"action": "start", "task_id": task.id, "fencing_token": f1}),
    );
    assert_eq!(started["structuredContent"]["task"]["status"], "working");
    let blk_rev = agy.call(
        "context_task_update",
        json!({"action": "block", "task_id": task.id, "fencing_token": f1, "reason": "waiting on dt spec"}),
    )["structuredContent"]["task"]["revision"]
        .as_i64()
        .expect("rev");
    let f2 = agy.call(
        "context_task_update",
        json!({"action": "resume", "task_id": task.id, "expected_revision": blk_rev}),
    )["structuredContent"]["task"]["active_fencing_token"]
        .as_i64()
        .expect("f2");
    assert!(f2 > f1);

    let imp_id = agy.call(
        "context_publish",
        json!({"kind": "implementation", "title": "OneEuro", "body": "Applied OneEuro filter."}),
    )["structuredContent"]["ref"]["id"]
        .as_str()
        .expect("id")
        .to_string();
    let done = agy.call(
        "context_task_update",
        json!({"action": "complete", "task_id": task.id, "fencing_token": f2, "result_entry_id": imp_id}),
    );
    assert_eq!(done["structuredContent"]["task"]["status"], "completed");
    let done_rev = done["structuredContent"]["task"]["revision"]
        .as_i64()
        .expect("rev");
    let tid_str = task.id.clone();
    let ver = host
        .run_on_workspace(&ws, &db, 256, move |s| {
            s.verify_task(&Actor::human("User"), &tid_str, done_rev, true, None)
        })
        .expect("verify");
    assert_eq!(ver.status, TaskStatus::Verified);

    let c1 = agy.call(
        "context_claim",
        json!({"action": "acquire", "rel_path": "src/hand.rs", "worktree_key": "wt-main"}),
    );
    assert_eq!(c1["structuredContent"]["advisory_only"], true);
    assert_eq!(c1["structuredContent"]["acquired"], true);
    let cid = c1["structuredContent"]["claim"]["id"]
        .as_str()
        .expect("cid")
        .to_string();

    // Second descendant cannot hijack active single-claim managed pane; it pairs manually instead.
    host.open_pairing_window().expect("pair");
    let mut codex = LiveMcp::spawn_zero_flag(&sock);
    codex.initialize();
    let _ = codex.call("context_pair_info", json!({}));
    let pair = host.list_pending_pairs().remove(0);
    host.approve_pending_pair_with_policy(
        &ws,
        &db,
        &tid,
        &pair.pair_id,
        AuthorizationMode::ExplicitUserThreadWrite,
        Some(ProviderId::parse("codex").expect("codex")),
        "Codex 01".into(),
    )
    .expect("approve codex");
    let c2 = codex.call(
        "context_claim",
        json!({"action": "acquire", "rel_path": "src/hand.rs", "worktree_key": "wt-main"}),
    );
    assert_eq!(c2["structuredContent"]["acquired"], false);
    assert_eq!(
        c2["structuredContent"]["conflict"]["conflicting_owner"],
        "agy:pane-agy-01"
    );
    assert_eq!(
        agy.call(
            "context_claim",
            json!({"action": "release", "claim_id": cid})
        )["structuredContent"]["released"],
        true
    );
    assert_eq!(
        codex.call(
            "context_claim",
            json!({"action": "acquire", "rel_path": "src/hand.rs", "worktree_key": "wt-main"}),
        )["structuredContent"]["acquired"],
        true
    );
    // Closing/unregistering Agy's pane must immediately revoke its SQLite grant.
    host.unregister_managed_pane("pane-agy-01");
    assert_eq!(agy.call("context_search", json!({}))["isError"], true);
    agy.close();
    codex.close();
    host.shutdown();
}
