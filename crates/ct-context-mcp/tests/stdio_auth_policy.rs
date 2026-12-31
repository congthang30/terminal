#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use ct_core::context::{
    Actor, AuthorizationMode, EntryKind, OperationIdentity, ProviderId, PublishInput,
    SharedStateRuntime, WorkspaceId,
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
fn p0_02_default_managed_and_manual_bindings_are_read_only_until_explicitly_approved() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db = tmp.path().join("ws_p0_02").join("context.sqlite");
    let ws = WorkspaceId::parse("ws_p0_02_ro").expect("ws");
    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws, &db).expect("enable");

    let (tid, req_ref) = host
        .run_on_workspace(&ws, &db, 512, |s| {
            let thr = s.create_thread("Hand Tracking")?;
            let rec = s.publish(
                &Actor::human("User"),
                &OperationIdentity::mint_manual()?,
                PublishInput {
                    thread_id: thr.id.clone(),
                    kind: EntryKind::Requirement,
                    body: "Fix wrist jitter in hand model.".into(),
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
            Ok((thr.id, rec.entry_ref))
        })
        .expect("seed");

    // 1. Default Managed Launch (register_managed_pane) MUST default to Read-Only!
    let _ = host
        .register_managed_pane(
            "pane-ro".into(),
            std::process::id(),
            Some(ProviderId::parse("codex").expect("codex")),
            true,
            Some((&ws, &db, &tid, "Codex RO".into())),
        )
        .expect("reg default ro");
    let mut managed = LiveMcp::spawn(&sock, Some("codex"));
    managed.initialize();
    assert_eq!(managed.call("context_search", json!({}))["isError"], false);
    assert_eq!(
        managed.call(
            "context_read",
            json!({"ref": {"id": req_ref.id.as_str(), "version": req_ref.version}})
        )["isError"],
        false
    );
    assert_eq!(
        err_code(&managed.call(
            "context_publish",
            json!({"kind": "analysis", "body": "Should be denied on default RO"})
        )),
        "DENIED",
        "default managed launch must not auto-grant write scope"
    );
    assert_eq!(
        err_code(&managed.call(
            "context_claim",
            json!({"action": "acquire", "rel_path": "src/hand.rs"})
        )),
        "DENIED"
    );
    managed.close();
    host.unregister_managed_pane("pane-ro");

    // 2. Default Manual Pairing (approve_pending_pair with None) MUST also be Read-Only!
    host.open_pairing_window().expect("open pair");
    let mut manual_ro = LiveMcp::spawn(&sock, Some("agy"));
    manual_ro.initialize();
    let _ = manual_ro.call("context_pair_info", json!({}));
    let pair = host.list_pending_pairs().remove(0);
    host.approve_pending_pair(&ws, &db, &tid, &pair.pair_id, None, "Agy RO".into())
        .expect("approve ro");
    assert_eq!(
        manual_ro.call("context_search", json!({}))["isError"],
        false
    );
    assert_eq!(
        err_code(&manual_ro.call(
            "context_publish",
            json!({"kind": "implementation", "body": "Denied on default manual pair"})
        )),
        "DENIED"
    );
    manual_ro.close();

    // 3. Explicit user Read+Write approval unlocks Tool publish.
    let mut manual_rw = LiveMcp::spawn(&sock, Some("agy"));
    manual_rw.initialize();
    let _ = manual_rw.call("context_pair_info", json!({}));
    let pair2 = host.list_pending_pairs().remove(0);
    host.approve_pending_pair_with_policy(
        &ws,
        &db,
        &tid,
        &pair2.pair_id,
        AuthorizationMode::ExplicitUserThreadWrite,
        Some(ProviderId::parse("agy").expect("agy")),
        "Agy 01".into(),
    )
    .expect("approve rw");
    let pub_ok = manual_rw.call(
        "context_publish",
        json!({"kind": "implementation", "title": "Fix", "body": "Explicitly approved write."}),
    );
    assert_eq!(pub_ok["isError"], false);
    manual_rw.close();
    host.shutdown();
}
