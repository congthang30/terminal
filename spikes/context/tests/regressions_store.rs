use ct_context_spike::fixtures::{THREAD_HAND, WS_W, build_mn_mocap_store};
use ct_context_spike::store::{PublishRequest, ReadRequest};
use ct_context_spike::types::{ContextKind, ContextRef, ErrorCode};

#[test]
fn p0_02_unauthorized_supersede_cannot_mutate_or_broaden_acl() {
    let mut store = build_mn_mocap_store();
    let canary_ref = ContextRef {
        id: "canary_codex1_only".into(),
        version: 1,
    };
    let rev_before = store.workspaces[WS_W].current_revision;
    let used_before = store.workspaces[WS_W].used_bytes;
    let receipts_before = store.receipts.len();

    // Agy 01 cannot read canary_codex1_only -> must NOT be able to supersede it either!
    let err = store
        .publish(
            "conn_agy_01",
            "ns",
            "unauth_sup_1",
            &PublishRequest {
                kind: ContextKind::Decision,
                body: "Hijacked v2".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: Some(canary_ref.clone()),
                details: None,
            },
        )
        .expect_err("unauthorized actor must not supersede invisible entry");
    assert!(matches!(err.code, ErrorCode::NotFound | ErrorCode::Denied));
    assert_eq!(store.workspaces[WS_W].current_revision, rev_before);
    assert_eq!(store.workspaces[WS_W].used_bytes, used_before);
    assert_eq!(store.receipts.len(), receipts_before);

    // Original entry must remain readable by Codex 01 and still effective.
    let still_ok = store
        .read(
            "conn_codex_01",
            &ReadRequest {
                reference: canary_ref.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect("Codex 01 original entry must remain intact");
    assert!(still_ok.body.contains("CANARY_SAME_THREAD_RESTRICTED_BODY"));

    // When Codex 01 (the authorized owner) supersedes canary_codex1_only, v2 MUST preserve ACL!
    let v2 = store
        .publish(
            "conn_codex_01",
            "ns",
            "auth_sup_1",
            &PublishRequest {
                kind: ContextKind::Decision,
                body: "Restricted v2 for Codex 01 only".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: Some(canary_ref.clone()),
                details: None,
            },
        )
        .expect("owner supersede must succeed");
    assert_eq!(v2.reference.version, 2);
    assert_ne!(
        v2.reference.id, canary_ref.id,
        "STORAGE.md requires unique entry.id per version row"
    );
    let agy_read_v2 = store
        .read(
            "conn_agy_01",
            &ReadRequest {
                reference: v2.reference,
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("v2 must preserve restricted ACL and stay invisible to Agy 01");
    assert_eq!(agy_read_v2.code, ErrorCode::NotFound);
}

#[test]
fn p0_03_non_atomic_supersede_on_quota_failure_preserves_v1() {
    let mut store = build_mn_mocap_store();
    let v1 = store
        .publish(
            "conn_codex_01",
            "ns",
            "atom_v1",
            &PublishRequest {
                kind: ContextKind::Analysis,
                body: "Original analysis v1".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: None,
                details: None,
            },
        )
        .expect("publish v1");
    let rev_after_v1 = store.workspaces[WS_W].current_revision;
    if let Some(ws) = store.workspaces.get_mut(WS_W) {
        ws.quota_bytes = ws.used_bytes + 16;
    }

    let err = store
        .publish(
            "conn_codex_01",
            "ns",
            "atom_v2_quota",
            &PublishRequest {
                kind: ContextKind::Analysis,
                body: "Updated analysis v2 exceeding remaining quota".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: Some(v1.reference.clone()),
                details: None,
            },
        )
        .expect_err("quota failure must fail publish");
    assert_eq!(err.code, ErrorCode::Quota);
    assert_eq!(store.workspaces[WS_W].current_revision, rev_after_v1);

    // v1 MUST still be effective and readable!
    let read_v1 = store
        .read(
            "conn_codex_01",
            &ReadRequest {
                reference: v1.reference,
                bytes: None,
                cursor: None,
            },
        )
        .expect("v1 must remain effective after failed supersede");
    assert_eq!(read_v1.body, "Original analysis v1");
}

#[test]
fn p1_01_stale_review_blocked_on_actionable_read_and_publish_parent() {
    let mut store = build_mn_mocap_store();
    let impl_v1 = store
        .publish(
            "conn_agy_01",
            "ns",
            "impl_v1",
            &PublishRequest {
                kind: ContextKind::Implementation,
                body: "Implementation v1".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: None,
                details: None,
            },
        )
        .expect("impl v1");
    let review = store
        .publish(
            "conn_claude_01",
            "ns",
            "rev_1",
            &PublishRequest {
                kind: ContextKind::Review,
                body: "Review targeting impl v1".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: Some(vec![impl_v1.reference.clone()]),
                supersedes: None,
                details: None,
            },
        )
        .expect("review v1");
    let _impl_v2 = store
        .publish(
            "conn_agy_01",
            "ns",
            "impl_v2",
            &PublishRequest {
                kind: ContextKind::Implementation,
                body: "Implementation v2".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: Some(impl_v1.reference),
                details: None,
            },
        )
        .expect("impl v2");

    // Actionable context_read of stale review MUST return STALE_VERSION!
    let stale_read = store
        .read(
            "conn_agy_01",
            &ReadRequest {
                reference: review.reference.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("actionable read of stale review must be blocked");
    assert_eq!(stale_read.code, ErrorCode::StaleVersion);

    // Publishing fix using stale review as parent MUST return STALE_VERSION!
    let stale_fix = store
        .publish(
            "conn_agy_01",
            "ns",
            "fix_on_stale",
            &PublishRequest {
                kind: ContextKind::Fix,
                body: "Fix based on stale review".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: Some(vec![review.reference]),
                supersedes: None,
                details: None,
            },
        )
        .expect_err("publish with stale parent must fail");
    assert_eq!(stale_fix.code, ErrorCode::StaleVersion);
}

#[test]
fn p2_failed_delete_does_not_allocate_revision_and_success_updates_thread_rev() {
    let mut store = build_mn_mocap_store();
    let rev_before = store.workspaces[WS_W].current_revision;
    let err = store
        .delete_entry(
            WS_W,
            THREAD_HAND,
            &ContextRef {
                id: "nonexistent_999".into(),
                version: 1,
            },
        )
        .expect_err("missing delete must fail");
    assert_eq!(err.code, ErrorCode::NotFound);
    assert_eq!(
        store.workspaces[WS_W].current_revision, rev_before,
        "failed delete must not allocate revision"
    );

    let pub1 = store
        .publish(
            "conn_codex_01",
            "ns",
            "del_target",
            &PublishRequest {
                kind: ContextKind::Analysis,
                body: "To be deleted".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: None,
                details: None,
            },
        )
        .expect("publish");
    assert_eq!(
        store.workspaces[WS_W].threads[THREAD_HAND].last_changed_revision,
        pub1.committed_revision
    );
}
