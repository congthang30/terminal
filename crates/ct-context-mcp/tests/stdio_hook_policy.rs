#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::Write;
use std::process::{Command, Stdio};

use ct_core::context::{
    ContextStore, ConversationKey, DEFAULT_GRANT_TTL_MS, EntryKind, StoreConfig, WorkspaceId,
};
use serde_json::json;

#[test]
fn p1_03_production_db_policy_kill_switch_audit_and_agy_exit_5_without_consent_file() {
    let tmp = tempfile::tempdir().expect("tmp");
    let db_path = tmp.path().join("ws_hook_prod").join("context.sqlite");
    let ws_id = WorkspaceId::parse("ws_p1_03_prod").expect("ws");
    let mut store =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let thread = store.create_thread("Prod Hook Thread").expect("thr");

    // 1. `--ingest-hook agy` MUST exit 5 even without `--consent-file`!
    let agy_out = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"))
        .args(["--ingest-hook", "agy"])
        .output()
        .expect("run agy hook");
    assert_eq!(agy_out.status.code(), Some(5));

    // 2. Issuing Agy hook grant in store MUST fail closed!
    let conv = ConversationKey::parse("conv_prod_99").expect("conv");
    assert!(
        store
            .issue_conversation_hook_grant(
                "agy",
                &thread.id,
                conv.clone(),
                vec!["1.6.7".into()],
                EntryKind::Analysis,
                DEFAULT_GRANT_TTL_MS,
            )
            .is_err()
    );

    // 3. Issue production conversation-verified hook grant + durable DB policy for codex!
    let _ = store
        .issue_conversation_hook_grant(
            "codex",
            &thread.id,
            conv.clone(),
            vec!["0.179.0".into()],
            EntryKind::Analysis,
            DEFAULT_GRANT_TTL_MS,
        )
        .expect("issue hook grant");

    let run_db_hook = |payload: &str| -> i32 {
        let mut child = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"))
            .args([
                "--ingest-hook",
                "codex",
                "--db",
                &db_path.to_string_lossy(),
                "--workspace-id",
                ws_id.as_str(),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(payload.as_bytes())
            .expect("write");
        child
            .wait_with_output()
            .expect("wait")
            .status
            .code()
            .unwrap_or(-1)
    };

    let ok_payload = json!({
        "hook_event": "Stop",
        "cli_version": "0.179.0",
        "session_id": conv.as_str(),
        "turn_id": "turn_db_1",
        "terminal_status": "completed",
        "last_assistant_message": "Verified final analysis persisted via DB consent policy."
    })
    .to_string();
    assert_eq!(run_db_hook(&ok_payload), 0);

    let pol = store
        .get_auto_publish_policy("codex")
        .expect("get")
        .expect("policy");
    assert!(pol.last_publish_ref.is_some());

    // Workspace kill switch immediately blocks subsequent turns & records last_reject_reason!
    store
        .set_auto_publish_kill_switch(None, true)
        .expect("kill switch");
    let turn2 = json!({
        "hook_event": "Stop",
        "cli_version": "0.179.0",
        "session_id": conv.as_str(),
        "turn_id": "turn_db_2",
        "terminal_status": "completed",
        "last_assistant_message": "Blocked by workspace kill switch."
    })
    .to_string();
    assert_eq!(run_db_hook(&turn2), 4);
    let pol2 = store
        .get_auto_publish_policy("codex")
        .expect("get")
        .expect("policy");
    assert_eq!(pol2.last_reject_reason.as_deref(), Some("KillSwitchActive"));

    // Revoke policy disables consent AND revokes its SQLite grant!
    assert!(store.revoke_auto_publish_policy("codex").expect("revoke"));
    assert!(store.list_active_grants().expect("grants").is_empty());
}
