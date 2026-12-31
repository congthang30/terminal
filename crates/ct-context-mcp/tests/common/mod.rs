#![allow(clippy::expect_used, reason = "shared MCP E2E test harness")]

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};

use ct_core::context::{
    AuthorizationMode, EntryKind, EntryRef, ProviderId, PublishInput, SharedStateRuntime, ThreadId,
    WorkspaceId,
};
use serde_json::{Value, json};

pub struct McpChild {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    stderr: ChildStderr,
    next_id: u64,
}

impl McpChild {
    pub fn spawn(path: &Path, use_xdg_discovery: bool, provider: &str) -> Self {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"));
        if use_xdg_discovery {
            cmd.env("XDG_DATA_HOME", path)
                .env_remove("CT_CONTEXT_BOOTSTRAP_SOCKET");
        } else {
            cmd.env("CT_CONTEXT_BOOTSTRAP_SOCKET", path);
        }
        cmd.arg("--provider").arg(provider);
        Self::from_cmd(cmd)
    }

    fn from_cmd(mut cmd: Command) -> Self {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn ct-context-mcp");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        let stderr = child.stderr.take().expect("stderr");
        Self {
            child,
            stdin,
            stdout,
            stderr,
            next_id: 1,
        }
    }

    pub fn rpc(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let raw = serde_json::to_string(
            &json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
        )
        .expect("enc");
        writeln!(self.stdin, "{raw}").expect("w");
        self.stdin.flush().expect("fl");
        let mut line = String::new();
        self.stdout.read_line(&mut line).expect("r");
        serde_json::from_str(line.trim()).expect("dec")
    }

    pub fn init(&mut self) {
        let r = self.rpc("initialize", json!({"protocolVersion":"2025-11-25"}));
        assert_eq!(r["result"]["protocolVersion"], "2025-11-25");
    }

    pub fn call(&mut self, name: &str, args: Value) -> Value {
        self.rpc("tools/call", json!({"name":name,"arguments":args}))["result"].clone()
    }

    pub fn close_and_read_stderr(mut self) -> String {
        drop(self.stdin);
        assert!(self.child.wait().expect("wait").success());
        let mut buf = String::new();
        self.stderr.read_to_string(&mut buf).expect("read stderr");
        buf
    }
}

pub fn err_code(res: &Value) -> String {
    assert_eq!(res["isError"], true, "expected error, got {res}");
    let txt = res["content"][0]["text"].as_str().expect("txt");
    serde_json::from_str::<Value>(txt).expect("json")["code"]
        .as_str()
        .expect("code")
        .to_string()
}

pub struct PairTarget<'a> {
    pub host: &'a SharedStateRuntime,
    pub ws: &'a WorkspaceId,
    pub db: &'a Path,
    pub tid: &'a ThreadId,
}

pub fn pair_and_approve(
    target: &PairTarget<'_>,
    cli: &mut McpChild,
    mode: AuthorizationMode,
    provider: &str,
    label: &str,
) {
    let info = cli.call("context_pair_info", json!({}));
    assert_eq!(info["isError"], false, "pair_info failed: {info}");
    let fp = info["structuredContent"]["fingerprint"]
        .as_str()
        .expect("fingerprint");
    let pair_id = target
        .host
        .list_pending_pairs()
        .into_iter()
        .find(|p| p.fingerprint == fp)
        .expect("pending pair matching fingerprint")
        .pair_id;
    target
        .host
        .approve_pending_pair_with_policy(
            target.ws,
            target.db,
            target.tid,
            &pair_id,
            mode,
            Some(ProviderId::parse(provider).expect("prov")),
            label.into(),
        )
        .expect("approve pair");
}

pub fn simple_publish(
    thread_id: ThreadId,
    kind: EntryKind,
    title: &str,
    body: &str,
    supersedes: Option<EntryRef>,
) -> PublishInput {
    PublishInput {
        thread_id,
        kind,
        title: Some(title.into()),
        body: body.into(),
        summary: None,
        tags: Vec::new(),
        task_id: None,
        parents: Vec::new(),
        supersedes,
        details: None,
        source_turn: None,
        audience_principals: None,
        verification_status: None,
        allow_duplicate_intent: false,
    }
}
