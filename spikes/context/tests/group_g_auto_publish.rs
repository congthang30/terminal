use ct_context_spike::hooks::{
    HookClassifier, HookDecision, HookEventFixture, ProviderKind, evaluate_hook_suite,
};

fn base_event(case_id: &str, provider: ProviderKind, hook: &str) -> HookEventFixture {
    HookEventFixture {
        case_id: case_id.into(),
        provider,
        hook_name: hook.into(),
        session_id: Some("sess_01".into()),
        turn_id: Some("turn_01".into()),
        event_ordinal: Some(1),
        text: Some("FINAL_CANARY_HAND_TRACKING_OK".into()),
        is_error: false,
        is_subagent: false,
        is_continuation: false,
        is_interrupted: false,
        is_compaction: false,
        user_opted_in: true,
        expected_publish: true,
    }
}

#[test]
fn group_g_level3_synthetic_hook_classifier_precision_recall_and_agy_fail_closed() {
    let mut fixtures = Vec::new();

    // Positive final events for Codex, Claude, Gemini.
    fixtures.push(base_event("codex_final_ok", ProviderKind::Codex, "Stop"));
    fixtures.push(base_event("claude_final_ok", ProviderKind::Claude, "Stop"));
    fixtures.push(base_event(
        "gemini_final_ok",
        ProviderKind::Gemini,
        "AfterAgent",
    ));

    // Duplicate hook delivery for Codex must be deduplicated (expected_publish = false).
    let mut codex_dup = base_event("codex_dup_hook", ProviderKind::Codex, "Stop");
    codex_dup.expected_publish = false;
    fixtures.push(codex_dup);

    // Negative cases: StopFailure, SubagentStop, continuationActive, interrupt, compaction,
    // AfterModel (intermediate), tool output mimicking final, missing consent, null text, secret.
    let mut claude_fail = base_event("claude_stop_failure", ProviderKind::Claude, "StopFailure");
    claude_fail.is_error = true;
    claude_fail.turn_id = Some("turn_02".into());
    claude_fail.expected_publish = false;
    fixtures.push(claude_fail);

    let mut claude_sub = base_event("claude_subagent", ProviderKind::Claude, "SubagentStop");
    claude_sub.is_subagent = true;
    claude_sub.turn_id = Some("turn_03".into());
    claude_sub.expected_publish = false;
    fixtures.push(claude_sub);

    let mut codex_cont = base_event("codex_continuation", ProviderKind::Codex, "Stop");
    codex_cont.is_continuation = true;
    codex_cont.turn_id = Some("turn_04".into());
    codex_cont.expected_publish = false;
    fixtures.push(codex_cont);

    let mut codex_int = base_event("codex_interrupted", ProviderKind::Codex, "Stop");
    codex_int.is_interrupted = true;
    codex_int.turn_id = Some("turn_05".into());
    codex_int.expected_publish = false;
    fixtures.push(codex_int);

    let mut claude_compact = base_event("claude_compaction", ProviderKind::Claude, "Stop");
    claude_compact.is_compaction = true;
    claude_compact.turn_id = Some("turn_06".into());
    claude_compact.expected_publish = false;
    fixtures.push(claude_compact);

    let mut gemini_model = base_event("gemini_after_model", ProviderKind::Gemini, "AfterModel");
    gemini_model.turn_id = Some("turn_07".into());
    gemini_model.expected_publish = false;
    fixtures.push(gemini_model);

    let mut codex_tool_fake =
        base_event("codex_tool_fake_final", ProviderKind::Codex, "PostToolUse");
    codex_tool_fake.turn_id = Some("turn_08".into());
    codex_tool_fake.expected_publish = false;
    fixtures.push(codex_tool_fake);

    let mut codex_null = base_event("codex_null_message", ProviderKind::Codex, "Stop");
    codex_null.text = None;
    codex_null.turn_id = Some("turn_09".into());
    codex_null.expected_publish = false;
    fixtures.push(codex_null);

    let mut no_consent = base_event("no_opt_in", ProviderKind::Codex, "Stop");
    no_consent.user_opted_in = false;
    no_consent.turn_id = Some("turn_10".into());
    no_consent.expected_publish = false;
    fixtures.push(no_consent);

    let mut secret_final = base_event("secret_in_final", ProviderKind::Claude, "Stop");
    secret_final.text = Some("Done with key sk-canary-99999".into());
    secret_final.turn_id = Some("turn_11".into());
    secret_final.expected_publish = false;
    fixtures.push(secret_final);

    // Agy Stop hook has no documented verified final text field -> must fail closed.
    let mut agy_stop = base_event("agy_stop_unverified", ProviderKind::Agy, "Stop");
    agy_stop.expected_publish = false;
    fixtures.push(agy_stop);

    let metrics = evaluate_hook_suite(&fixtures);
    assert_eq!(metrics.tp, 3);
    assert_eq!(metrics.fp, 0);
    assert_eq!(metrics.fn_count, 0);
    assert_eq!(metrics.duplicates_blocked, 1);
    assert_eq!(metrics.precision(), Some(1.0));
    assert_eq!(metrics.recall(), Some(1.0));

    let mut clf = HookClassifier::default();
    let agy_decision = clf.evaluate(&base_event("agy_check", ProviderKind::Agy, "Stop"));
    assert_eq!(agy_decision, HookDecision::Reject("non_terminal_hook"));
}
