#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::process::Command;

use ct_core::context::{ContextStore, StoreConfig, WorkspaceId};
use tempfile::tempdir;

#[test]
fn m3_ct_runtime_and_ct_context_mcp_produce_identical_runtime_delivery() {
    let dir = tempdir().expect("tmp");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::parse("ws_parity_test").expect("ws");
    // R30-02: runtime CLI opens registered DBs in non-creating mode; initialize store first.
    drop(ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("init store"));
    let rt_bin = env!("CARGO_BIN_EXE_ct-runtime");
    let mcp_bin = env!("CARGO_BIN_EXE_ct-context-mcp");

    let ver = Command::new(rt_bin)
        .arg("--version")
        .output()
        .expect("ct-runtime --version");
    assert!(ver.status.success());
    assert!(String::from_utf8_lossy(&ver.stdout).contains("ct-runtime"));

    // Capture a message via ct-runtime
    let cap = Command::new(rt_bin)
        .args([
            "--runtime-capture",
            "--db",
            db.to_str().expect("db"),
            "--workspace-id",
            ws.as_str(),
            "--provider",
            "agy",
            "--instance-id",
            "ag_agy_parity_01",
            "--display-name",
            "Agy 01",
            "--role",
            "assistant",
            "--event-id",
            "evt_parity_1",
            "--text",
            "CT-RUNTIME-PARITY-PROOF-42",
        ])
        .output()
        .expect("ct-runtime capture");
    assert!(
        cap.status.success(),
        "capture stderr: {}",
        String::from_utf8_lossy(&cap.stderr)
    );

    // Register codex instance in the same workspace
    let cap_codex = Command::new(rt_bin)
        .args([
            "--runtime-capture",
            "--db",
            db.to_str().expect("db"),
            "--workspace-id",
            ws.as_str(),
            "--provider",
            "codex",
            "--instance-id",
            "ag_codex_parity_01",
            "--display-name",
            "Codex 01",
            "--role",
            "user",
            "--event-id",
            "evt_parity_2",
            "--text",
            "Init Codex",
        ])
        .output()
        .expect("ct-runtime capture codex");
    assert!(cap_codex.status.success());

    // Deliver via ct-runtime and via legacy ct-context-mcp and compare stdout
    let deliver_args = [
        "--runtime-deliver",
        "--db",
        db.to_str().expect("db"),
        "--workspace-id",
        ws.as_str(),
        "--provider",
        "codex",
        "--instance-id",
        "ag_codex_parity_01",
        "--delivery-format",
        "plain",
        "--prompt",
        "Agy 01 nói gì?",
    ];
    let out_rt = Command::new(rt_bin)
        .args(deliver_args)
        .output()
        .expect("rt deliver");
    let out_mcp = Command::new(mcp_bin)
        .args(deliver_args)
        .output()
        .expect("mcp deliver");
    assert!(out_rt.status.success());
    assert!(out_mcp.status.success());

    let txt_rt = String::from_utf8_lossy(&out_rt.stdout);
    let txt_mcp = String::from_utf8_lossy(&out_mcp.stdout);
    assert!(txt_rt.contains("CT-RUNTIME-PARITY-PROOF-42"));
    let strip_seq = |s: &str| {
        s.lines()
            .filter(|l| !l.starts_with("workspace="))
            .collect::<Vec<_>>()
            .join("\n")
    };
    assert_eq!(
        strip_seq(&txt_rt),
        strip_seq(&txt_mcp),
        "ct-runtime and ct-context-mcp must match"
    );
}
