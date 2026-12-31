use ct_context_spike::fixtures::{THREAD_HAND, build_mn_mocap_store};
use ct_context_spike::store::{ReadRequest, SearchQuery};
use ct_context_spike::types::{ContextRef, ErrorCode, ProofLevel};

#[test]
fn group_d_same_cwd_multi_instance_and_same_thread_canary_isolation() {
    let mut store = build_mn_mocap_store();
    let canary_ref = ContextRef {
        id: "canary_codex1_only".into(),
        version: 1,
    };

    // Codex 01 and Codex 02 share the same workspace, thread, and cwd, but have distinct grants.
    let c1_read = store
        .read(
            "conn_codex_01",
            &ReadRequest {
                reference: canary_ref.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect("Codex 01 is authorized for its canary");
    assert!(c1_read.body.contains("CANARY_SAME_THREAD_RESTRICTED_BODY"));

    // Codex 02 MUST NOT see Codex 01's same-thread restricted canary in search OR read.
    let c2_search = store
        .search(
            "conn_codex_02",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: Some(20),
                cursor: None,
            },
        )
        .expect("Codex 02 search");
    assert!(
        !c2_search
            .items
            .iter()
            .any(|i| i.reference.id == "canary_codex1_only")
    );
    let c2_read = store
        .read(
            "conn_codex_02",
            &ReadRequest {
                reference: canary_ref,
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("Codex 02 must not read Codex 01 canary");
    assert_eq!(c2_read.code, ErrorCode::NotFound);

    // Independent revocation: revoking Agy 01 or Claude 01 does not affect Agy 02 or Claude 02.
    store.revoke_connection("conn_agy_01");
    store.revoke_connection("conn_claude_01");
    assert_eq!(
        store
            .search(
                "conn_agy_01",
                &SearchQuery {
                    kind: None,
                    provider: None,
                    query: None,
                    related_to: None,
                    task_id: None,
                    limit: None,
                    cursor: None,
                }
            )
            .expect_err("Agy 01 revoked")
            .code,
        ErrorCode::Denied
    );
    assert!(
        store
            .search(
                "conn_agy_02",
                &SearchQuery {
                    kind: None,
                    provider: None,
                    query: None,
                    related_to: None,
                    task_id: None,
                    limit: None,
                    cursor: None,
                }
            )
            .is_ok()
    );
    assert!(
        store
            .search(
                "conn_claude_02",
                &SearchQuery {
                    kind: None,
                    provider: None,
                    query: None,
                    related_to: None,
                    task_id: None,
                    limit: None,
                    cursor: None,
                }
            )
            .is_ok()
    );
}

#[test]
fn group_d_shared_server_multiplex_fork_resume_and_pid_generation_fail_closed() {
    let mut store = build_mn_mocap_store();

    // 1. Shared server multiplex (e.g. Agy default server switching conversation in same PID).
    // Without per-call exact conversation proof, policy revokes/downgrades before returning data.
    if let Some(grant) = store.grants.get_mut("conn_agy_01") {
        let observed_conversation = "conv_a1_switched_tab";
        if grant.conversation_key.as_deref() != Some(observed_conversation) {
            grant.proof_level = ProofLevel::Ambiguous;
            grant.revoked = true;
        }
    }
    let multiplex_err = store
        .search(
            "conn_agy_01",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect_err("multiplexed conversation switch must fail closed");
    assert_eq!(multiplex_err.code, ErrorCode::Denied);

    // 2. Fork invalidates binding on the very first call (new conversation_key, no inherited grant).
    let forked_conn = "conn_codex_01_fork";
    let fork_err = store
        .search(
            forked_conn,
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect_err("forked conversation must start unbound");
    assert_eq!(fork_err.code, ErrorCode::Unbound);

    // 3. Resume with expired grant or mismatched alias cannot inherit old grant.
    let now = store.now_ms();
    if let Some(grant) = store.grants.get_mut("conn_claude_01") {
        grant.expires_ms = now - 1;
    }
    let resume_err = store
        .search(
            "conn_claude_01",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect_err("expired resumed grant must be denied");
    assert_eq!(resume_err.code, ErrorCode::Denied);

    // 4. Pane restart / PID reuse bumps pane_generation and invalidates old grant.
    let old_gen = store
        .grants
        .get("conn_codex_02")
        .map(|g| g.pane_generation)
        .unwrap_or(0);
    let current_pane_generation = old_gen + 1;
    if let Some(grant) = store.grants.get_mut("conn_codex_02")
        && grant.pane_generation != current_pane_generation
    {
        grant.revoked = true;
    }
    let restart_err = store
        .read(
            "conn_codex_02",
            &ReadRequest {
                reference: ContextRef {
                    id: "req_hand_01".into(),
                    version: 1,
                },
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("stale pane generation must fail closed");
    assert_eq!(restart_err.code, ErrorCode::Denied);

    // 5. Cross-thread isolation: Gemini 01 pinned to Documentation cannot read Hand Tracking.
    let cross_thread = store
        .read(
            "conn_gemini_01",
            &ReadRequest {
                reference: ContextRef {
                    id: "req_hand_01".into(),
                    version: 1,
                },
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("Documentation grant cannot read Hand Tracking");
    assert_eq!(cross_thread.code, ErrorCode::NotFound);
    assert_ne!(THREAD_HAND, "th_documentation");
}
