use ct_context_spike::fixtures::{THREAD_HAND, WS_W, build_mn_mocap_store};
use ct_context_spike::store::{PublishRequest, ReadRequest, SearchQuery};
use ct_context_spike::types::{
    CURSOR_TTL_MS, ContextKind, DUPLICATE_WINDOW_MS, ErrorCode, SpikeClock,
};

fn simple_pub(body: &str) -> PublishRequest {
    PublishRequest {
        kind: ContextKind::Analysis,
        body: body.into(),
        title: None,
        summary: None,
        tags: None,
        task_id: None,
        parents: None,
        supersedes: None,
        details: None,
    }
}

#[test]
fn p0_02_non_owner_cannot_supersede_public_entry_without_explicit_permission() {
    let mut store = build_mn_mocap_store();
    let v1 = store
        .publish("conn_codex_01", "ns", "own_v1", &simple_pub("Codex owned"))
        .expect("v1");
    let rev_before = store.workspaces[WS_W].current_revision;

    let mut hijack = simple_pub("Agy trying to overwrite Codex entry");
    hijack.supersedes = Some(v1.reference.clone());
    let err = store
        .publish("conn_agy_01", "ns", "hijack_1", &hijack)
        .expect_err("non-owner without supersede permission must be denied");
    assert_eq!(err.code, ErrorCode::Denied);
    assert_eq!(store.workspaces[WS_W].current_revision, rev_before);

    let still_v1 = store
        .read(
            "conn_agy_01",
            &ReadRequest {
                reference: v1.reference,
                bytes: None,
                cursor: None,
            },
        )
        .expect("v1 stays effective");
    assert_eq!(still_v1.body, "Codex owned");
}

#[test]
fn p0_03_receipt_failure_and_conflicting_supersede_are_atomic() {
    let mut store = build_mn_mocap_store();
    let v1 = store
        .publish("conn_codex_01", "ns", "rc_v1", &simple_pub("Atomic v1"))
        .expect("v1");
    let rev_before = store.workspaces[WS_W].current_revision;
    let used_before = store.workspaces[WS_W].used_bytes;

    // Simulate receipt commit failure -> zero state mutation!
    store.fail_next_receipt_commit = true;
    let mut req_v2 = simple_pub("Atomic v2");
    req_v2.supersedes = Some(v1.reference.clone());
    let err = store
        .publish("conn_codex_01", "ns", "rc_v2_fail", &req_v2)
        .expect_err("simulated receipt failure");
    assert_eq!(err.code, ErrorCode::Busy);
    assert_eq!(store.workspaces[WS_W].current_revision, rev_before);
    assert_eq!(store.workspaces[WS_W].used_bytes, used_before);
    assert!(
        store
            .read(
                "conn_codex_01",
                &ReadRequest {
                    reference: v1.reference.clone(),
                    bytes: None,
                    cursor: None,
                },
            )
            .is_ok()
    );

    // First supersede succeeds, competing supersede targeting v1 fails with STALE_VERSION.
    let v2 = store
        .publish("conn_codex_01", "ns", "rc_v2_ok", &req_v2)
        .expect("first supersede");
    assert_eq!(v2.reference.version, 2);
    assert_ne!(v2.reference.id, v1.reference.id);
    let mut competing = simple_pub("Competing v2");
    competing.supersedes = Some(v1.reference);
    let err2 = store
        .publish("conn_codex_01", "ns", "rc_v2_compete", &competing)
        .expect_err("competing supersede must fail");
    assert_eq!(err2.code, ErrorCode::StaleVersion);
}

#[test]
fn p1_05_clock_expiries_cursor_ttl_duplicate_window_and_system_clock() {
    assert!(SpikeClock::System.now_ms() > 1_700_000_000_000);

    let mut store = build_mn_mocap_store();
    let p1 = store
        .search(
            "conn_codex_01",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: Some(1),
                cursor: None,
            },
        )
        .expect("page 1");
    let cursor = p1.next.expect("cursor");

    // Advance beyond cursor TTL -> cursor expires and is cleaned up!
    store.advance_ms(CURSOR_TTL_MS + 1);
    let exp_cur = store
        .search(
            "conn_codex_01",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: Some(1),
                cursor: Some(cursor),
            },
        )
        .expect_err("expired cursor must fail");
    assert_eq!(exp_cur.code, ErrorCode::StaleCursor);
    store.prune_expired_cursors();
    assert!(store.cursors.is_empty());

    // Duplicate window expiry allows intentional repeated publish after window elapses.
    let first = store
        .publish("conn_codex_01", "ns", "dup_k1", &simple_pub("Same report"))
        .expect("first publish");
    let within = store
        .publish("conn_codex_01", "ns", "dup_k2", &simple_pub("Same report"))
        .expect_err("duplicate within 5 min window blocked");
    assert_eq!(within.code, ErrorCode::PossibleDuplicate);

    store.advance_ms(DUPLICATE_WINDOW_MS + 1);
    let after = store
        .publish("conn_codex_01", "ns", "dup_k3", &simple_pub("Same report"))
        .expect("intentional repeat after duplicate window succeeds");
    assert_ne!(after.reference.id, first.reference.id);

    // Grant TTL expiry denies further calls.
    store.advance_ms(30_000_000);
    let grant_exp = store
        .search(
            "conn_codex_01",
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
        .expect_err("expired grant must be denied");
    assert_eq!(grant_exp.code, ErrorCode::Denied);
    assert!(store.workspaces[WS_W].threads.contains_key(THREAD_HAND));
}
