#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::fs;

use ct_core::context::{
    Actor, AgentId, AgentInstanceId, ContextStore, EntrySource, ProviderId, RuntimeConfig,
    SessionId, SharedStateRuntime, StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, NativeIdentityStatus, RegisterAgentInstance,
    StartSessionInput, sync_workspace_native_sessions_in,
};
use tempfile::tempdir;

#[test]
fn m8_p0_01_mcp_off_durably_revokes_sqlite_grants_and_does_not_revive_on_re_enable() {
    let dir = tempdir().expect("tmp");
    let sock = dir.path().join("bootstrap.sock");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");

    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("store");
    store.set_workspace_enabled(true).expect("enable");
    let thr = store.create_thread("General").expect("thread");
    drop(store);

    let rt =
        SharedStateRuntime::new_with_config(sock, RuntimeConfig { mcp_enabled: true }).expect("rt");
    rt.enable_workspace(&ws, &db).expect("enable ws");

    let (_, gid) = rt
        .register_managed_pane_cas(
            "ws:pane-1".into(),
            std::process::id(),
            ProviderId::parse("codex").ok(),
            true,
            Some((&ws, &db, &thr.id, "Codex 01".into())),
            None,
        )
        .expect("managed bind");
    let gid = gid.expect("grant id");

    // Verify grant is active in SQLite before MCP OFF
    let active_before = rt
        .run_on_workspace(&ws, &db, 256, {
            let gid = gid.clone();
            move |s| {
                let grants = s.list_active_grants()?;
                Ok(grants.iter().any(|g| g.id == gid && g.revoked_ms.is_none()))
            }
        })
        .expect("list grants");
    assert!(active_before, "grant should be active before MCP OFF");

    // Turn MCP OFF -> SQLite grant MUST be durably revoked!
    rt.set_mcp_enabled(false).expect("disable mcp");
    assert!(!rt.is_ipc_running());

    let revoked_after_off = rt
        .run_on_workspace(&ws, &db, 256, {
            let gid = gid.clone();
            move |s| {
                let grants = s.list_active_grants()?;
                Ok(!grants.iter().any(|g| g.id == gid))
            }
        })
        .expect("check revoked");
    assert!(
        revoked_after_off,
        "MCP OFF must durably revoke active SQLite grants"
    );

    // Turning MCP back ON must NOT revive the old grant
    rt.set_mcp_enabled(true).expect("re-enable mcp");
    let actor = Actor::human("User");
    let still_revoked = rt
        .run_on_workspace(&ws, &db, 256, move |s| {
            Ok(s.verify_active_grant_instance(&gid, &actor).is_err())
        })
        .expect("verify still revoked");
    assert!(still_revoked, "re-enabling MCP must not revive old grants");
}

#[test]
fn m8_p0_02_active_conversation_survives_24h_orphan_cleanup_and_resumes_safely() {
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
    let rollout = codex_root.join("sessions/2026/12/31/rollout-24h-test.jsonl");
    let meta = serde_json::json!({ "type": "session_meta", "payload": { "cwd": root_str } });
    let mk_msg = |role: &str, text: &str| {
        let pt = if role == "user" {
            "input_text"
        } else {
            "output_text"
        };
        serde_json::json!({
            "type": "response_item",
            "payload": { "type": "message", "role": role, "content": [{ "type": pt, "text": text }] }
        })
    };

    let day1 = 1_000_000_i64;
    let day2 = day1 + 25 * 3600 * 1000;
    let day3 = day2 + 25 * 3600 * 1000;

    let lines_day1 = format!(
        "{}\n{}\n{}\n",
        meta,
        mk_msg("user", "Day 1 prompt"),
        mk_msg("assistant", "Day 1 reply")
    );
    fs::write(&rollout, &lines_day1).expect("w1");
    assert_eq!(
        sync_workspace_native_sessions_in(
            &mut store,
            &ws_root,
            &agy_root,
            &codex_root,
            &claude_root,
            day1
        )
        .expect("sync day1"),
        2
    );

    // Day 2: new message arrives -> session last_seen_at must advance so 24h orphan cleanup does NOT close it!
    let lines_day2 = format!("{}{}\n", lines_day1, mk_msg("assistant", "Day 2 reply"));
    fs::write(&rollout, &lines_day2).expect("w2");
    assert_eq!(
        sync_workspace_native_sessions_in(
            &mut store,
            &ws_root,
            &agy_root,
            &codex_root,
            &claude_root,
            day2
        )
        .expect("sync day2"),
        1
    );
    let sessions_day2 = store.list_runtime_sessions(true).expect("sessions");
    assert_eq!(sessions_day2.len(), 1);
    let sid = sessions_day2[0].session_id.clone();
    assert!(
        sessions_day2[0].last_seen_at >= day2 - 1000,
        "capture must advance runtime_session.last_seen_at"
    );

    // Run orphan cleanup at day2 + 1h -> active session must stay open
    let closed_active = store
        .cleanup_orphan_sessions(day2 - 23 * 3600 * 1000, day2 + 3600 * 1000)
        .expect("cleanup");
    assert_eq!(closed_active, 0);

    // Now simulate >24h inactivity -> orphan cleanup closes the session
    let closed_idle = store
        .cleanup_orphan_sessions(day3 - 24 * 3600 * 1000, day3)
        .expect("cleanup idle");
    assert_eq!(closed_idle, 1);
    assert!(
        store
            .get_runtime_session(&sid)
            .expect("s")
            .ended_at
            .is_some()
    );

    // Day 3: user resumes chatting in the same verified native session -> MUST resume and capture!
    let lines_day3 = format!("{}{}\n", lines_day2, mk_msg("assistant", "Day 3 reply"));
    fs::write(&rollout, &lines_day3).expect("w3");
    assert_eq!(
        sync_workspace_native_sessions_in(
            &mut store,
            &ws_root,
            &agy_root,
            &codex_root,
            &claude_root,
            day3 + 1000
        )
        .expect("sync day3"),
        1,
        "verified native session closed by orphan cleanup must resume on new message"
    );

    // Rejected session must NEVER be reopened by sync
    store
        .reject_runtime_session(&sid, day3 + 2000)
        .expect("reject");
    let lines_day4 = format!("{}{}\n", lines_day3, mk_msg("assistant", "Day 4 blocked"));
    fs::write(&rollout, &lines_day4).expect("w4");
    assert_eq!(
        sync_workspace_native_sessions_in(
            &mut store,
            &ws_root,
            &agy_root,
            &codex_root,
            &claude_root,
            day3 + 3000
        )
        .expect("sync rejected"),
        0,
        "rejected session must never be reopened"
    );
}

#[test]
fn m8_p1_01_02_native_sync_never_hijacks_unverified_pane_session() {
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

    // Register a brand-new unverified Codex pane
    let pane_inst = AgentInstanceId::generate().expect("inst");
    let pane_sid = SessionId::generate().expect("sid");
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("aid"),
            instance_id: pane_inst.clone(),
            provider_id: ProviderId::parse("codex").expect("prov"),
            display_name: "Codex Pane".into(),
            terminal_id: "pane-1".into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::FullConversationShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: 500,
        })
        .expect("reg");
    store
        .start_runtime_session(StartSessionInput {
            session_id: pane_sid.clone(),
            instance_id: pane_inst.clone(),
            provider_session_id: None,
            terminal_id: "pane-1".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 500,
        })
        .expect("start pane");

    // Old Codex transcript exists in workspace
    let root_str = ws_root.to_string_lossy().to_string();
    let rollout = codex_root.join("sessions/2026/12/31/rollout-old-transcript.jsonl");
    let meta = serde_json::json!({ "type": "session_meta", "payload": { "cwd": root_str } });
    let msg = serde_json::json!({
        "type": "response_item",
        "payload": { "type": "message", "role": "assistant", "content": [{ "type": "output_text", "text": "OLD-TRANSCRIPT" }] }
    });
    fs::write(&rollout, format!("{meta}\n{msg}\n")).expect("write");

    assert_eq!(
        sync_workspace_native_sessions_in(
            &mut store,
            &ws_root,
            &agy_root,
            &codex_root,
            &claude_root,
            1000
        )
        .expect("sync"),
        1
    );

    // Pane session MUST still be open and NOT hijacked!
    let pane_session = store.get_runtime_session(&pane_sid).expect("pane session");
    assert!(
        pane_session.ended_at.is_none(),
        "native sync must never close an unverified pane's tracked session"
    );
    let agents = store.list_agent_instances().expect("agents");
    assert_eq!(
        agents.len(),
        2,
        "old transcript must get its own native instance"
    );
    let _ = EntrySource::Tool;
}
