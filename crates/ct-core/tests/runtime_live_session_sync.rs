use std::error::Error;
use std::fs;
use std::path::Path;

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ProviderId, StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, RegisterAgentInstance, ResolveContextRequest,
    TokenBudgetPreset, compile_context_package, sync_workspace_native_sessions_in,
};
use rusqlite::Connection;
use tempfile::TempDir;

type TestResult = Result<(), Box<dyn Error>>;

fn setup_fake_agy(agy_root: &Path, ws_root: &Path, other_root: &Path) -> TestResult {
    let db_path = agy_root.join("conversation_summaries.db");
    let conn = Connection::open(&db_path)?;
    conn.execute(
        "CREATE TABLE conversation_summaries (
            conversation_id TEXT PRIMARY KEY,
            workspace_uris TEXT NOT NULL,
            last_modified_time DATETIME NOT NULL
        )",
        [],
    )?;
    let ws_uri = serde_json::to_string(&vec![format!("file://{}", ws_root.display())])?;
    let other_uri = serde_json::to_string(&vec![format!("file://{}", other_root.display())])?;
    conn.execute(
        "INSERT INTO conversation_summaries(conversation_id,workspace_uris,last_modified_time)
         VALUES (?1,?2,'2026-12-31 17:27:00+00:00'),(?3,?4,'2026-12-31 17:28:00+00:00')",
        rusqlite::params!["conv-mn-mocap-001", ws_uri, "conv-other-999", other_uri],
    )?;

    let target_logs = agy_root.join("brain/conv-mn-mocap-001/.system_generated/logs");
    fs::create_dir_all(&target_logs)?;
    fs::write(
        target_logs.join("transcript_full.jsonl"),
        concat!(
            "{\"step_index\":1,\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"status\":\"DONE\",\"content\":\"<USER_REQUEST>hi</USER_REQUEST>\"}\n",
            "{\"step_index\":2,\"source\":\"MODEL\",\"type\":\"PLANNER_RESPONSE\",\"status\":\"DONE\",\"thinking\":\"secret internal reasoning\",\"content\":\"Hi! How can I help you with mn-mocap today?\"}\n"
        ),
    )?;

    let other_logs = agy_root.join("brain/conv-other-999/.system_generated/logs");
    fs::create_dir_all(&other_logs)?;
    fs::write(
        other_logs.join("transcript_full.jsonl"),
        "{\"step_index\":1,\"source\":\"USER_EXPLICIT\",\"type\":\"USER_INPUT\",\"status\":\"DONE\",\"content\":\"TOP_SECRET_OTHER_WORKSPACE\"}\n",
    )?;
    Ok(())
}

#[test]
fn live_session_sync_captures_workspace_agy_codex_claude_and_serves_readonly_codex() -> TestResult {
    let dir = TempDir::new()?;
    let ws_root = dir.path().join("mn-mocap");
    let other_root = dir.path().join("other-repo");
    fs::create_dir_all(&ws_root)?;
    fs::create_dir_all(&other_root)?;

    let agy_root = dir.path().join("agy-home");
    let codex_root = dir.path().join("codex-home");
    let claude_root = dir.path().join("claude-home");
    fs::create_dir_all(&agy_root)?;
    setup_fake_agy(&agy_root, &ws_root, &other_root)?;

    let codex_sess_dir = codex_root.join("sessions/2026/12/31");
    fs::create_dir_all(&codex_sess_dir)?;
    fs::write(
        codex_sess_dir.join("rollout-2026-12-31-abc.jsonl"),
        format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"cwd\":\"{}\"}}}}\n\
             {{\"type\":\"event_msg\",\"payload\":{{\"type\":\"agent_reasoning\",\"text\":\"hidden chain\"}}}}\n\
             {{\"type\":\"event_msg\",\"payload\":{{\"type\":\"user_message\",\"message\":\"check hand tracking\"}}}}\n\
             {{\"type\":\"event_msg\",\"payload\":{{\"type\":\"agent_message\",\"message\":\"Verified hand tracker pipeline.\"}}}}\n",
            ws_root.display()
        ),
    )?;

    let ws_id = WorkspaceId::generate()?;
    let db_path = dir.path().join("context.sqlite");
    let mut store = ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone()))?;

    // Opt-in guard: while Shared Context is disabled, zero messages are synced.
    store.set_workspace_enabled(false)?;
    let before = sync_workspace_native_sessions_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        1_700_000_000_000,
    )?;
    assert_eq!(before, 0);

    store.set_workspace_enabled(true)?;
    let synced = sync_workspace_native_sessions_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        1_700_000_010_000,
    )?;
    assert_eq!(synced, 4);

    // Re-sync is strictly idempotent.
    let resynced = sync_workspace_native_sessions_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        1_700_000_020_000,
    )?;
    assert_eq!(resynced, 0);

    // Register a fresh Codex pane instance and checkpoint WAL.
    let codex_pane_inst = AgentInstanceId::generate()?;
    store.register_agent_instance(RegisterAgentInstance {
        agent_id: AgentId::generate()?,
        instance_id: codex_pane_inst.clone(),
        provider_id: ProviderId::parse("codex")?,
        display_name: "OpenAI Codex".into(),
        terminal_id: "pane-2".into(),
        capabilities: Vec::new(),
        permission_scope: AgentPermissionScope::FullConversationShared,
        runtime_status: AgentRuntimeStatus::Active,
        now_ms: 1_700_000_020_000,
    })?;
    store.checkpoint_wal()?;
    drop(store);

    // Open strictly read-only (simulating Codex workspace-write sandbox) and resolve the exact user prompt.
    let ro_store = ContextStore::open_read_only(&db_path, ws_id)?;
    let bundle = ro_store.resolve_context(ResolveContextRequest {
        requesting_instance_id: codex_pane_inst,
        prompt: "m thấy đoạn chat t với agy k".into(),
        thread_id: None,
        now_ms: 1_700_000_025_000,
    })?;
    let pkg = compile_context_package(&bundle, TokenBudgetPreset::Standard, &[]);
    let rendered: String = pkg
        .sections
        .iter()
        .map(|s| s.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("hi"), "expected user 'hi' in: {rendered}");
    assert!(
        rendered.contains("Hi! How can I help you with mn-mocap today?"),
        "expected Agy reply in: {rendered}"
    );
    assert!(!rendered.contains("secret internal reasoning"));
    assert!(!rendered.contains("TOP_SECRET_OTHER_WORKSPACE"));
    Ok(())
}
