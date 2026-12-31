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

fn setup_fake_codex_modern(codex_root: &Path, ws_root: &Path) -> TestResult {
    let codex_sess_dir = codex_root.join("sessions/2026/12/31");
    fs::create_dir_all(&codex_sess_dir)?;
    // Simulate Codex 0.179.0's ~20 KB base_instructions inside line 1 session_meta.
    let large_base_instr = "x".repeat(22_000);
    fs::write(
        codex_sess_dir.join("rollout-2026-12-31-modern.jsonl"),
        format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"base_instructions\":\"{large_base_instr}\",\"cwd\":\"{}\"}}}}\n\
             {{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"id\":\"dev-1\",\"role\":\"developer\",\"content\":[{{\"type\":\"input_text\",\"text\":\"SYSTEM_PROMPT_HIDDEN\"}}]}}}}\n\
             {{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"id\":\"env-1\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"<environment_context>cwd</environment_context>\"}}]}}}}\n\
             {{\"type\":\"response_item\",\"payload\":{{\"type\":\"reasoning\",\"id\":\"rsn-1\",\"summary\":[]}}}}\n\
             {{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"id\":\"u-1\",\"role\":\"user\",\"content\":[{{\"type\":\"input_text\",\"text\":\"xin chào\"}}]}}}}\n\
             {{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"id\":\"c-1\",\"role\":\"assistant\",\"phase\":\"commentary\",\"content\":[{{\"type\":\"output_text\",\"text\":\"thinking aloud\"}}]}}}}\n\
             {{\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"id\":\"a-1\",\"role\":\"assistant\",\"phase\":\"final_answer\",\"content\":[{{\"type\":\"output_text\",\"text\":\"Xin chào! Mình có thể giúp gì cho bạn?\"}}]}}}}\n",
            ws_root.display()
        ),
    )?;
    Ok(())
}

#[test]
fn live_session_sync_captures_workspace_agy_and_codex_bidirectionally_and_readonly() -> TestResult {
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
    setup_fake_codex_modern(&codex_root, &ws_root)?;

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

    let codex_pane_inst = AgentInstanceId::generate()?;
    let agy_pane_inst = AgentInstanceId::generate()?;
    for (inst, prov, name, tid) in [
        (&codex_pane_inst, "codex", "OpenAI Codex", "pane-1"),
        (&agy_pane_inst, "agy", "Antigravity CLI", "pane-2"),
    ] {
        store.register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate()?,
            instance_id: inst.clone(),
            provider_id: ProviderId::parse(prov)?,
            display_name: name.into(),
            terminal_id: tid.into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::FullConversationShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: 1_700_000_020_000,
        })?;
    }
    store.checkpoint_wal()?;
    drop(store);

    // Direction 1: Codex reads Agy strictly read-only.
    let ro_store = ContextStore::open_read_only(&db_path, ws_id)?;
    let codex_bundle = ro_store.resolve_context(ResolveContextRequest {
        requesting_instance_id: codex_pane_inst,
        prompt: "m thấy đoạn chat t với agy k".into(),
        thread_id: None,
        now_ms: 1_700_000_025_000,
    })?;
    let codex_pkg = compile_context_package(&codex_bundle, TokenBudgetPreset::Standard, &[]);
    let codex_text: String = codex_pkg
        .sections
        .iter()
        .map(|s| s.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(codex_text.contains("Hi! How can I help you with mn-mocap today?"));
    assert!(!codex_text.contains("secret internal reasoning"));
    assert!(!codex_text.contains("TOP_SECRET_OTHER_WORKSPACE"));

    // Direction 2: Agy reads Codex 0.179.0 modern rollout (excluding developer/env/commentary).
    let agy_bundle = ro_store.resolve_context(ResolveContextRequest {
        requesting_instance_id: agy_pane_inst,
        prompt: "t vừa nhắn với codex gì vậy".into(),
        thread_id: None,
        now_ms: 1_700_000_026_000,
    })?;
    let agy_pkg = compile_context_package(&agy_bundle, TokenBudgetPreset::Standard, &[]);
    let agy_text: String = agy_pkg
        .sections
        .iter()
        .map(|s| s.content.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(agy_text.contains("xin chào"), "got: {agy_text}");
    assert!(
        agy_text.contains("Xin chào! Mình có thể giúp gì cho bạn?"),
        "got: {agy_text}"
    );
    assert!(!agy_text.contains("SYSTEM_PROMPT_HIDDEN"));
    assert!(!agy_text.contains("environment_context"));
    assert!(!agy_text.contains("thinking aloud"));
    Ok(())
}
