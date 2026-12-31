use ct_context_spike::fixtures::{THREAD_HAND, build_mn_mocap_store};
use ct_context_spike::pairing_os::read_proc_identity;
use ct_context_spike::store::{ReadRequest, SearchQuery};
use ct_context_spike::types::{ContextRef, ErrorCode};

fn empty_search() -> SearchQuery {
    SearchQuery {
        kind: None,
        provider: None,
        query: None,
        related_to: None,
        task_id: None,
        limit: Some(20),
        cursor: None,
    }
}

#[test]
fn policy_same_cwd_multi_instance_and_same_thread_canary_isolation() {
    let mut store = build_mn_mocap_store();
    let canary_ref = ContextRef {
        id: "canary_codex1_only".into(),
        version: 1,
    };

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

    // Codex 02 in same workspace, thread, and cwd cannot see Codex 01's restricted canary.
    let c2_search = store
        .search("conn_codex_02", &empty_search())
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

    // Revoking Agy 01 and Claude 01 does not affect Agy 02 or Claude 02.
    store.revoke_connection("conn_agy_01");
    store.revoke_connection("conn_claude_01");
    assert_eq!(
        store
            .search("conn_agy_01", &empty_search())
            .expect_err("Agy 01 revoked")
            .code,
        ErrorCode::Denied
    );
    assert!(store.search("conn_agy_02", &empty_search()).is_ok());
    assert!(store.search("conn_claude_02", &empty_search()).is_ok());
}

#[test]
fn policy_enforces_conversation_switch_fork_expiry_and_pane_generation() {
    // POLICY TEST ONLY: verifies OracleStore::active_grant() denies calls when
    // conversation_key, pane_generation, expiry, or fork state changes.
    // Automatic detection of native host conversation switching without host signals
    // remains NOT VERIFIED and fails closed.
    let mut store = build_mn_mocap_store();

    // 1. Conversation switch reported for inst_a1 -> active_grant fails closed automatically.
    assert!(store.search("conn_agy_01", &empty_search()).is_ok());
    store.notify_conversation_changed("inst_a1", "conv_a1_switched_tab");
    assert_eq!(
        store
            .search("conn_agy_01", &empty_search())
            .expect_err("mismatched conversation must be denied by active_grant")
            .code,
        ErrorCode::Denied
    );

    // 2. Fork starts with a new connection/conversation -> unbound, zero inherited grant.
    assert_eq!(
        store
            .search("conn_codex_01_fork", &empty_search())
            .expect_err("forked conversation must start unbound")
            .code,
        ErrorCode::Unbound
    );

    // 3. Pane restart bumps active pane_generation -> old grant denied by active_grant.
    assert!(store.search("conn_codex_02", &empty_search()).is_ok());
    store.set_active_pane_generation("inst_c2", 2);
    assert_eq!(
        store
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
            .expect_err("stale pane generation must be denied")
            .code,
        ErrorCode::Denied
    );

    // 4. Resume after TTL expiry -> denied via clock advancement (no manual revoked flag).
    store.advance_ms(28_800_001);
    assert_eq!(
        store
            .search("conn_claude_01", &empty_search())
            .expect_err("expired grant must be denied on resume")
            .code,
        ErrorCode::Denied
    );
}

#[test]
fn detection_boundary_cwd_collision_vs_os_proc_identity() {
    // DETECTION TEST: demonstrates why cwd+mtime cannot distinguish two agents in the same cwd,
    // whereas OS /proc/<pid>/stat supplies verifiable (pid, ppid, start_ticks) per process.
    let shared_cwd = "/tmp/mn-mocap-same-cwd";
    let instance_a_cwd = shared_cwd;
    let instance_b_cwd = shared_cwd;
    assert_eq!(
        instance_a_cwd, instance_b_cwd,
        "cwd alone collides for same-cwd instances"
    );

    let self_pid = std::process::id();
    let proc_id = read_proc_identity(self_pid).expect("read /proc/<pid>/stat");
    assert_eq!(proc_id.pid, self_pid);
    assert!(proc_id.start_ticks > 0);
    assert_ne!(THREAD_HAND, "th_documentation");
}
