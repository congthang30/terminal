#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use ct_core::context::ingest::AutoPublishConsent;
use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ConnectionVerificationLevel, ContextStore,
    ConversationKey, CreateGrantInput, DEFAULT_GRANT_TTL_MS, EntryKind, GrantScope, SearchInput,
    StoreConfig, WorkspaceId,
};
use serde_json::json;

fn run_hook_bin(
    provider: &str,
    consent_path: &Path,
    db_path: &Path,
    grant_id: Option<&str>,
    conn_id: Option<&str>,
    payload: &str,
) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ct-context-mcp"));
    cmd.arg("--ingest-hook")
        .arg(provider)
        .arg("--consent-file")
        .arg(consent_path)
        .arg("--db")
        .arg(db_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(g) = grant_id {
        cmd.arg("--grant-id").arg(g);
    }
    if let Some(c) = conn_id {
        cmd.arg("--connection-id").arg(c);
    }
    let mut child = cmd.spawn().expect("spawn hook cli");
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(payload.as_bytes())
        .expect("write payload");
    let out = child.wait_with_output().expect("wait");
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn hook_cli_persists_to_sqlite_replays_idempotently_and_fails_closed_on_negatives() {
    let tmp = tempfile::tempdir().expect("tmp");
    let db_path = tmp.path().join("ws_hook").join("context.sqlite");
    let ws_id = WorkspaceId::parse("ws_hook_e2e").expect("ws");
    let mut store =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let thread = store.create_thread("Auto Publish Test").expect("thr");

    let conv = ConversationKey::parse("conv_codex_live_1").expect("conv");
    let inst = AgentInstanceId::generate().expect("inst");
    let conn = ConnectionId::generate().expect("conn");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: thread.id.clone(),
            principal: "codex".into(),
            instance_id: inst,
            connection_id: conn.clone(),
            conversation_key: Some(conv.clone()),
            scope: GrantScope::read_write_at(ConnectionVerificationLevel::ConversationVerified),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");

    let consent = AutoPublishConsent {
        enabled: true,
        kill_switch_active: false,
        provider_id: "codex".into(),
        allowed_versions: vec!["0.179.0".into()],
        workspace_id: ws_id.clone(),
        thread_id: thread.id.clone(),
        expected_conversation: conv.clone(),
        allowed_kind: EntryKind::Analysis,
        expires_ms: i64::MAX / 2,
    };
    let consent_path = tmp.path().join("consent_codex.json");
    std::fs::write(&consent_path, serde_json::to_vec(&consent).expect("enc")).expect("write");

    let payload = json!({
        "hook_event": "Stop",
        "cli_version": "0.179.0",
        "session_id": conv.as_str(),
        "turn_id": "turn_001",
        "output_ordinal": 0,
        "terminal_status": "completed",
        "last_assistant_message": "Phân tích hoàn tất: lỗi jitter nằm ở wrist filter."
    })
    .to_string();
    let (code1, err1) = run_hook_bin(
        "codex",
        &consent_path,
        &db_path,
        Some(grant.id.as_str()),
        Some(conn.as_str()),
        &payload,
    );
    assert_eq!(code1, 0, "accepted hook must persist and exit 0: {err1}");

    let found = store
        .search(&Actor::human("User"), &thread.id, SearchInput::default())
        .expect("search");
    assert_eq!(found.items.len(), 1, "entry must be committed in SQLite");

    // Duplicate replay of same turn_id -> exit 0 with ZERO duplicate entry!
    let (code2, _) = run_hook_bin(
        "codex",
        &consent_path,
        &db_path,
        Some(grant.id.as_str()),
        Some(conn.as_str()),
        &payload,
    );
    assert_eq!(code2, 0);
    let found_after = store
        .search(&Actor::human("User"), &thread.id, SearchInput::default())
        .expect("search");
    assert_eq!(found_after.items.len(), 1, "duplicate hook must replay");

    // Missing grant/connection auth -> exit 3 (never false 0!).
    let (code_no_auth, _) = run_hook_bin("codex", &consent_path, &db_path, None, None, &payload);
    assert_eq!(code_no_auth, 3);

    // Secret canary in final message -> exit 4 (rejected by privacy filter).
    let secret_payload = json!({
        "hook_event": "Stop",
        "cli_version": "0.179.0",
        "session_id": conv.as_str(),
        "turn_id": "turn_002",
        "terminal_status": "completed",
        "last_assistant_message": "Token is sk-proj-1234567890abcdefghijklmnop"
    })
    .to_string();
    let (code_secret, _) = run_hook_bin(
        "codex",
        &consent_path,
        &db_path,
        Some(grant.id.as_str()),
        Some(conn.as_str()),
        &secret_payload,
    );
    assert_eq!(code_secret, 4);

    // Agy Level 3 must ALWAYS exit 5 (UNSUPPORTED).
    let agy_consent = AutoPublishConsent {
        provider_id: "agy".into(),
        ..consent.clone()
    };
    let agy_consent_path = tmp.path().join("consent_agy.json");
    std::fs::write(
        &agy_consent_path,
        serde_json::to_vec(&agy_consent).expect("enc"),
    )
    .expect("write");
    let agy_payload = json!({
        "hook_event": "Stop",
        "conversation_id": conv.as_str(),
        "cli_version": "1.6.7"
    })
    .to_string();
    let (code_agy, _) = run_hook_bin(
        "agy",
        &agy_consent_path,
        &db_path,
        Some(grant.id.as_str()),
        Some(conn.as_str()),
        &agy_payload,
    );
    assert_eq!(code_agy, 5);

    // Revoked grant -> exit 3 (auth denied).
    store.revoke_grant(&grant.id).expect("revoke");
    let turn3_payload = json!({
        "hook_event": "Stop",
        "cli_version": "0.179.0",
        "session_id": conv.as_str(),
        "turn_id": "turn_003",
        "terminal_status": "completed",
        "last_assistant_message": "Should fail after revoke."
    })
    .to_string();
    let (code_revoked, _) = run_hook_bin(
        "codex",
        &consent_path,
        &db_path,
        Some(grant.id.as_str()),
        Some(conn.as_str()),
        &turn3_payload,
    );
    assert_eq!(code_revoked, 3);
}
