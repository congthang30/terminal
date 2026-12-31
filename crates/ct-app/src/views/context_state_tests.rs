#![allow(clippy::expect_used, reason = "unit test assertions")]

use ct_core::context::{
    AgentInstanceId, AuthorizationMode, ConnectionId, ConnectionStatus,
    ConnectionVerificationLevel, ConversationKey, EntryId, EntryRef, GrantBinding, GrantId,
    GrantScope, LiveConnectionRecord, PaneGeneration, ProviderId, StoreEpoch, ThreadId,
    WorkspaceId,
};

use crate::app_context::managed_pane_key;
use crate::views::context_state::{
    PaneBadgePhase, badge_phase_for_mode, eligible_handoff_targets_for_thread,
    extract_local_pane_id, format_pane_badge, parse_provider_filter, should_apply_thread_callback,
    should_trigger_live_refresh,
};

fn mk_grant(
    tid: &ThreadId,
    principal: &str,
    scope: GrantScope,
    conv: Option<&str>,
) -> GrantBinding {
    GrantBinding {
        id: GrantId::generate().expect("gid"),
        thread_id: tid.clone(),
        principal: principal.into(),
        instance_id: AgentInstanceId::generate().expect("iid"),
        connection_id: ConnectionId::generate().expect("cid"),
        conversation_key: conv.map(|s| ConversationKey::parse(s).expect("conv")),
        scope,
        policy_epoch: 1,
        binding_epoch: 1,
        expires_ms: 9000,
        revoked_ms: None,
    }
}

#[test]
fn eligible_handoff_targets_filters_readonly_single_doc_and_other_threads() {
    let tid_a = ThreadId::parse("thr_hand").expect("tid");
    let tid_b = ThreadId::parse("thr_other").expect("tid");
    let ws = WorkspaceId::parse("ws_app_test").expect("ws");

    let g_ro = mk_grant(&tid_a, "codex:ws:p1", GrantScope::read_only(), None);
    let g_1doc = mk_grant(
        &tid_a,
        "gemini:ws:p2",
        GrantScope::single_document(EntryRef {
            id: EntryId::parse("ent_1").expect("e"),
            version: 1,
        }),
        None,
    );
    let g_other = mk_grant(&tid_b, "claude:ws:p3", GrantScope::read_write_all(), None);
    let g_agy_1 = mk_grant(&tid_a, "agy:ws:p4", GrantScope::read_write_all(), None);
    let g_agy_2 = mk_grant(
        &tid_a,
        "agy:ws:p5",
        GrantScope::read_write_at(ConnectionVerificationLevel::ConversationVerified),
        Some("conv-agy-2"),
    );

    let live = vec![
        LiveConnectionRecord {
            connection_id: g_agy_1.connection_id.clone(),
            grant_id: Some(g_agy_1.id.clone()),
            principal: g_agy_1.principal.clone(),
            author_label: "Agy 01".into(),
            provider: Some(ProviderId::parse("agy").expect("p")),
            workspace_id: ws.clone(),
            thread_id: tid_a.clone(),
            pane_id: Some("ws:p4".into()),
            pane_generation: Some(PaneGeneration(1)),
            peer_pid: 4100,
            verification_level: ConnectionVerificationLevel::PaneVerified,
            status: ConnectionStatus::Authorized,
            expires_ms: 9000,
        },
        LiveConnectionRecord {
            connection_id: g_agy_2.connection_id.clone(),
            grant_id: Some(g_agy_2.id.clone()),
            principal: g_agy_2.principal.clone(),
            author_label: "Agy 02".into(),
            provider: Some(ProviderId::parse("agy").expect("p")),
            workspace_id: ws,
            thread_id: tid_a.clone(),
            pane_id: Some("ws:p5".into()),
            pane_generation: Some(PaneGeneration(1)),
            peer_pid: 4101,
            verification_level: ConnectionVerificationLevel::ConversationVerified,
            status: ConnectionStatus::Authorized,
            expires_ms: 9000,
        },
    ];

    let targets = eligible_handoff_targets_for_thread(
        &tid_a,
        &[g_ro, g_1doc, g_other, g_agy_1, g_agy_2],
        &live,
    );
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].display_name, "Agy 01");
    assert_eq!(targets[0].provider_label, "agy");
    assert_eq!(targets[0].scope_label, "Thread R/W");
    assert_eq!(targets[1].display_name, "Agy 02");
    assert_eq!(targets[1].scope_label, "Conv R/W");
}

#[test]
fn thread_callback_fencing_and_live_refresh_detect_stale_and_epoch_rotation() {
    assert!(should_apply_thread_callback(1, 1, 3, 3));
    assert!(!should_apply_thread_callback(2, 1, 3, 3));
    assert!(!should_apply_thread_callback(1, 1, 4, 3));

    let ep1 = StoreEpoch::parse("ep_1").expect("ep1");
    let ep2 = StoreEpoch::parse("ep_2").expect("ep2");
    assert!(!should_trigger_live_refresh(Some(&ep1), 10, &ep1, 10));
    assert!(should_trigger_live_refresh(Some(&ep1), 10, &ep1, 11));
    assert!(should_trigger_live_refresh(Some(&ep1), 10, &ep1, 8));
    assert!(should_trigger_live_refresh(Some(&ep1), 10, &ep2, 10));
    assert!(should_trigger_live_refresh(None, 0, &ep1, 0));
}

#[test]
fn managed_pane_key_and_badge_helpers_preserve_workspace_isolation() {
    let key_a = managed_pane_key("/tmp/ws-alpha", "pane-1");
    let key_b = managed_pane_key("/tmp/ws-beta", "pane-1");
    assert_ne!(key_a, key_b);
    assert_eq!(
        extract_local_pane_id("/tmp/ws-alpha", &key_a).as_deref(),
        Some("pane-1")
    );
    assert_eq!(extract_local_pane_id("/tmp/ws-beta", &key_a), None);

    assert_eq!(
        format_pane_badge("Hand Tracking", PaneBadgePhase::Connecting),
        "Hand Tracking · Connecting…"
    );
    assert_eq!(
        format_pane_badge(
            "Hand Tracking",
            badge_phase_for_mode(&AuthorizationMode::ReadOnly)
        ),
        "Hand Tracking · RO"
    );
    assert_eq!(
        format_pane_badge(
            "Hand Tracking",
            badge_phase_for_mode(&AuthorizationMode::ExplicitUserThreadWrite)
        ),
        "Hand Tracking · R/W"
    );

    let (p_none, unk_false) = parse_provider_filter(None);
    assert!(p_none.is_none() && !unk_false);
    let (p_none2, unk_true) = parse_provider_filter(Some("unknown"));
    assert!(p_none2.is_none() && unk_true);
    let (p_codex, unk_false2) = parse_provider_filter(Some("codex"));
    assert_eq!(
        p_codex.map(|p| p.as_str().to_string()),
        Some("codex".into())
    );
    assert!(!unk_false2);
}
