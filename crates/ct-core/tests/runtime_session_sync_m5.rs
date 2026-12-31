#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::fs;

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ProviderId, RuntimeConfig, SessionId,
    SharedStateRuntime, StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, NativeIdentityStatus, RegisterAgentInstance,
    StartSessionInput, sync_workspace_native_sessions_in,
};
use tempfile::tempdir;

#[test]
fn m5_multiple_native_sessions_get_distinct_instances_and_batch_idempotency() {
    let dir = tempdir().expect("tmp");
    let ws_root = dir.path().join("repo");
    let agy_root = dir.path().join("agy");
    let codex_root = dir.path().join("codex");
    let claude_root = dir.path().join("claude");
    fs::create_dir_all(&ws_root).expect("ws");
    fs::create_dir_all(codex_root.join("sessions/2026/12/31")).expect("codex dir");

    let db = dir.path().join("context.sqlite");
    let ws_id = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws_id)).expect("store");
    store.set_workspace_enabled(true).expect("enable");

    let root_str = ws_root.to_string_lossy().to_string();
    let rollout_1 = codex_root.join("sessions/2026/12/31/rollout-session-aaa.jsonl");
    let rollout_2 = codex_root.join("sessions/2026/12/31/rollout-session-bbb.jsonl");
    let meta = serde_json::json!({
        "type": "session_meta",
        "payload": { "cwd": root_str }
    });
    let mk_msg = |role: &str, text: &str| {
        let part_type = if role == "user" {
            "input_text"
        } else {
            "output_text"
        };
        serde_json::json!({
            "type": "response_item",
            "payload": {
                "type": "message",
                "role": role,
                "content": [{ "type": part_type, "text": text }]
            }
        })
    };
    fs::write(
        &rollout_1,
        format!(
            "{}\n{}\n{}\n",
            meta,
            mk_msg("user", "First Codex prompt"),
            mk_msg("assistant", "CODEX-SESSION-ONE-REPLY")
        ),
    )
    .expect("w1");
    fs::write(
        &rollout_2,
        format!(
            "{}\n{}\n{}\n",
            meta,
            mk_msg("user", "Second Codex prompt"),
            mk_msg("assistant", "CODEX-SESSION-TWO-REPLY")
        ),
    )
    .expect("w2");

    let inserted = sync_workspace_native_sessions_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        1_000_000,
    )
    .expect("sync 1");
    assert_eq!(inserted, 4);

    // Second sync must be 100% idempotent (zero duplicates)
    let replay = sync_workspace_native_sessions_in(
        &mut store,
        &ws_root,
        &agy_root,
        &codex_root,
        &claude_root,
        1_000_500,
    )
    .expect("sync 2");
    assert_eq!(replay, 0);

    // Two distinct Codex instances must be created (NOT collapsed into ag_codex_sync)
    let agents = store.list_agent_instances().expect("agents");
    assert_eq!(agents.len(), 2);
    assert!(
        agents
            .iter()
            .all(|a| a.instance_id.as_str() != "ag_codex_sync")
    );
    let names: Vec<&str> = agents.iter().map(|a| a.display_name.as_str()).collect();
    assert!(names.contains(&"Codex 01"));
    assert!(names.contains(&"Codex 02"));
}

#[test]
fn m5_restored_session_tracking_closes_on_unregister_with_mcp_off_and_orphans_cleaned() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");

    let rt = SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: false })
        .expect("rt");
    rt.enable_workspace(&ws, &db).expect("enable");

    let (active_sid, orphan_sid) = rt
        .run_on_workspace(&ws, &db, 512, |store| {
            let iid_active = AgentInstanceId::generate()?;
            let iid_orphan = AgentInstanceId::generate()?;
            for (iid, name, term) in [
                (&iid_active, "Agy 01", "pane-1"),
                (&iid_orphan, "Agy 02", "pane-old"),
            ] {
                store.register_agent_instance(RegisterAgentInstance {
                    agent_id: AgentId::generate()?,
                    instance_id: iid.clone(),
                    provider_id: ProviderId::parse("agy")?,
                    display_name: name.into(),
                    terminal_id: term.into(),
                    capabilities: Vec::new(),
                    permission_scope: AgentPermissionScope::FullConversationShared,
                    runtime_status: AgentRuntimeStatus::Active,
                    now_ms: 100,
                })?;
            }
            let s_active = SessionId::generate()?;
            store.start_runtime_session(StartSessionInput {
                session_id: s_active.clone(),
                instance_id: iid_active,
                provider_session_id: None,
                terminal_id: "pane-1".into(),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: store.now_ms(),
            })?;
            let s_orphan = SessionId::generate()?;
            store.start_runtime_session(StartSessionInput {
                session_id: s_orphan.clone(),
                instance_id: iid_orphan,
                provider_session_id: None,
                terminal_id: "pane-old".into(),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: 100,
            })?;
            Ok((s_active, s_orphan))
        })
        .expect("seed sessions");

    // Track restored session with MCP OFF, then unregister pane -> must close session
    rt.track_runtime_session(
        "ws:pane-1".into(),
        ws.clone(),
        db.clone(),
        active_sid.clone(),
    )
    .expect("track");
    rt.unregister_managed_pane("ws:pane-1");

    let ended = rt
        .run_on_workspace(&ws, &db, 256, move |store| {
            Ok(store.get_runtime_session(&active_sid)?.ended_at.is_some())
        })
        .expect("check ended");
    assert!(
        ended,
        "tracked session must end on pane close even with MCP OFF"
    );

    // Re-enabling workspace must clean up the >24h orphan session
    rt.enable_workspace(&ws, &db).expect("re-enable");
    let orphan_ended = rt
        .run_on_workspace(&ws, &db, 256, move |store| {
            Ok(store.get_runtime_session(&orphan_sid)?.ended_at.is_some())
        })
        .expect("check orphan");
    assert!(
        orphan_ended,
        "orphan session must be closed on enable_workspace"
    );
}
