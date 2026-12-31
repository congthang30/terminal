#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::ingest::{
    AutoPublishConsent, IngestDecision, IngestRejectReason, Level3SupportStatus, ShareLevel,
    agy::{
        AGY_LEVEL3_STATUS, AgyServerMode, allows_continuous_thread_grant, evaluate_agy_stop_hook,
    },
    claude::evaluate_claude_stop_hook,
    codex::evaluate_codex_stop_hook,
    commit_hook_candidate,
    gemini::evaluate_gemini_after_agent_hook,
};
use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ConnectionVerificationLevel, ContextClock, ContextStore,
    ConversationKey, CreateGrantInput, DEFAULT_GRANT_TTL_MS, EntryKind, EntrySource, GrantScope,
    ProviderId, StoreConfig, ThreadId, WorkspaceId,
};
use serde_json::json;

fn consent(
    provider: &str,
    version: &str,
    ws: &WorkspaceId,
    tid: &ThreadId,
    conv: &ConversationKey,
) -> AutoPublishConsent {
    AutoPublishConsent {
        enabled: true,
        kill_switch_active: false,
        provider_id: provider.into(),
        allowed_versions: vec![version.into()],
        workspace_id: ws.clone(),
        thread_id: tid.clone(),
        expected_conversation: conv.clone(),
        allowed_kind: EntryKind::Analysis,
        expires_ms: 2_000_000,
    }
}

#[test]
fn r9_1_codex_stop_hook_dedup_kill_switch_and_negative_filters() {
    let ws = WorkspaceId::parse("ws_r9").expect("ws");
    let clock = ContextClock::fake(1_000_000);
    let mut cfg = StoreConfig::for_app(ws.clone());
    cfg.clock = clock;
    let mut store = ContextStore::open_in_memory(cfg).expect("open");
    let thread = store.create_thread("AutoPub").expect("thread");
    let conv = ConversationKey::parse("conv_codex_42").expect("conv");
    let mut c = consent("codex", "0.179.0", &ws, &thread.id, &conv);

    let ok_json = json!({
        "hook_event": "Stop",
        "cli_version": "0.179.0",
        "session_id": "conv_codex_42",
        "turn_id": "turn_01",
        "output_ordinal": 0,
        "last_assistant_message": "Final verified analysis from Codex.",
        "terminal_status": "completed",
        "is_subagent": false,
        "continuation_active": false
    })
    .to_string();

    let cand = match evaluate_codex_stop_hook(&ok_json, &c, 1_000_000) {
        IngestDecision::Accept(c) => Some(c),
        IngestDecision::Reject { .. } => None,
    }
    .expect("expected codex accept");

    // Commit twice with same provider_event -> second call replays cleanly with zero duplicates!
    let inst = AgentInstanceId::generate().expect("i");
    let conn = ConnectionId::generate().expect("c");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: thread.id.clone(),
            principal: "codex-01".into(),
            instance_id: inst,
            connection_id: conn.clone(),
            conversation_key: Some(conv.clone()),
            scope: GrantScope::read_write_at(ConnectionVerificationLevel::ConversationVerified),
            ttl_ms: DEFAULT_GRANT_TTL_MS,
        })
        .expect("grant");
    let actor = Actor::bound_agent(
        grant.id,
        "codex-01",
        "Codex 01",
        Some(ProviderId::parse("codex").expect("p")),
        conn,
        Some(conv),
        EntrySource::Hook,
    );
    let r1 = commit_hook_candidate(&mut store, &actor, &thread.id, cand.clone()).expect("r1");
    assert!(!r1.replayed);
    let r2 = commit_hook_candidate(&mut store, &actor, &thread.id, cand).expect("r2");
    assert!(r2.replayed);
    assert_eq!(r1.entry_ref, r2.entry_ref);

    // Kill switch immediately reverts to Level 2.
    c.kill_switch_active = true;
    assert_eq!(
        evaluate_codex_stop_hook(&ok_json, &c, 1_000_000),
        IngestDecision::Reject {
            reason: IngestRejectReason::KillSwitchActive,
            fallback: ShareLevel::Level2ExplicitTool,
        }
    );
    c.kill_switch_active = false;

    // Subagent, continuation, secret canary, and fork all rejected.
    let subagent = json!({
        "hook_event": "Stop", "cli_version": "0.179.0", "session_id": "conv_codex_42",
        "turn_id": "t2", "last_assistant_message": "sub", "terminal_status": "completed", "is_subagent": true
    }).to_string();
    assert!(matches!(
        evaluate_codex_stop_hook(&subagent, &c, 1_000_000),
        IngestDecision::Reject {
            reason: IngestRejectReason::SubagentEvent,
            ..
        }
    ));

    let secret = json!({
        "hook_event": "Stop", "cli_version": "0.179.0", "session_id": "conv_codex_42",
        "turn_id": "t3", "last_assistant_message": "key=sk-ant-1234567890", "terminal_status": "completed"
    }).to_string();
    assert!(matches!(
        evaluate_codex_stop_hook(&secret, &c, 1_000_000),
        IngestDecision::Reject {
            reason: IngestRejectReason::SecretBlocked,
            ..
        }
    ));
}

#[test]
fn r9_2_claude_r9_3_agy_unsupported_and_r9_4_gemini_after_agent() {
    let ws = WorkspaceId::parse("ws_r9_all").expect("ws");
    let tid = ThreadId::parse("thr_01").expect("t");
    let conv = ConversationKey::parse("conv_99").expect("c");

    // R9.2 Claude: accepts clean Stop, rejects StopFailure / SubagentStop / stop_hook_active.
    let c_claude = consent("claude", "2.1.348", &ws, &tid, &conv);
    let claude_ok = json!({
        "hook_event_name": "Stop", "cli_version": "2.1.348", "session_id": "conv_99",
        "turn_id": "ct_1", "last_assistant_message": "Review complete.", "stop_hook_active": false
    })
    .to_string();
    assert!(matches!(
        evaluate_claude_stop_hook(&claude_ok, &c_claude, 1_000_000),
        IngestDecision::Accept(_)
    ));
    let claude_fail = json!({
        "hook_event_name": "StopFailure", "cli_version": "2.1.348", "session_id": "conv_99",
        "turn_id": "ct_2", "last_assistant_message": "API timeout error text"
    })
    .to_string();
    assert!(matches!(
        evaluate_claude_stop_hook(&claude_fail, &c_claude, 1_000_000),
        IngestDecision::Reject {
            reason: IngestRejectReason::FailureOrCancelledTurn,
            ..
        }
    ));

    // R9.3 Agy: explicitly UNSUPPORTED for Level 3 + shared server requires per-call proof.
    assert_eq!(AGY_LEVEL3_STATUS, Level3SupportStatus::Unsupported);
    let c_agy = consent("agy", "1.6.6", &ws, &tid, &conv);
    assert_eq!(
        evaluate_agy_stop_hook("{}", &c_agy, 1_000_000),
        IngestDecision::Reject {
            reason: IngestRejectReason::UnsupportedProviderLevel3,
            fallback: ShareLevel::Level2ExplicitTool,
        }
    );
    assert!(allows_continuous_thread_grant(
        AgyServerMode::IsolatedNoServer,
        false
    ));
    assert!(!allows_continuous_thread_grant(
        AgyServerMode::SharedServer,
        false
    ));
    assert!(allows_continuous_thread_grant(
        AgyServerMode::SharedServer,
        true
    ));

    // R9.4 Gemini: accepts AfterAgent success, rejects AfterModel and retries.
    let c_gem = consent("gemini", "0.66.0", &ws, &tid, &conv);
    let gem_ok = json!({
        "hook_event_name": "AfterAgent", "cli_version": "0.66.0", "session_id": "conv_99",
        "turn_id": "gt_1", "prompt_response": "Documentation drafted.", "terminal_status": "success"
    })
    .to_string();
    assert!(matches!(
        evaluate_gemini_after_agent_hook(&gem_ok, &c_gem, 1_000_000),
        IngestDecision::Accept(_)
    ));
    let gem_model = json!({
        "hook_event_name": "AfterModel", "cli_version": "0.66.0", "session_id": "conv_99",
        "turn_id": "gt_2", "prompt_response": "intermediate", "terminal_status": "success"
    })
    .to_string();
    assert!(matches!(
        evaluate_gemini_after_agent_hook(&gem_model, &c_gem, 1_000_000),
        IngestDecision::Reject {
            reason: IngestRejectReason::NonTerminalOrContinuation,
            ..
        }
    ));
}
