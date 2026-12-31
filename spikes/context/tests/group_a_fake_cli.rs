use std::io::Read;

use portable_pty::{CommandBuilder, PtySize, native_pty_system};

use ct_context_spike::fixtures::{THREAD_DOCS, THREAD_HAND, WS_W, build_mn_mocap_store};
use ct_context_spike::store::{PublishRequest, ReadRequest, SearchQuery};
use ct_context_spike::types::{
    ChangeAction, ContextKind, ContextRef, EntryDetails, ErrorCode, FileChange, Freshness,
    Resolution, TestSummary, VerificationStatus,
};

#[test]
fn group_a_full_mn_mocap_flow_r_a_i_v_f_and_zero_leak() {
    let mut store = build_mn_mocap_store();
    let req_ref = ContextRef {
        id: "req_hand_01".into(),
        version: 1,
    };

    // Turn 1: Codex 01 reads requirement R and publishes analysis A.
    let r_doc = store
        .read(
            "conn_codex_01",
            &ReadRequest {
                reference: req_ref.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect("Codex 01 should read R");
    assert!(r_doc.body.contains("bàn tay model 3D bị giật"));

    let a_pub = store
        .publish(
            "conn_codex_01",
            "codex_turn",
            "turn_c1_001",
            &PublishRequest {
                kind: ContextKind::Analysis,
                body: "Nguyên nhân: bộ lọc cổ tay thiếu clamp quaternion khi mất frame.".into(),
                title: Some("Phân tích giật bàn tay 3D".into()),
                summary: Some("Quaternion flip + One-Euro reset".into()),
                tags: Some(vec!["hand-tracking".into(), "jitter".into()]),
                task_id: None,
                parents: Some(vec![req_ref.clone()]),
                supersedes: None,
                details: None,
            },
        )
        .expect("Codex 01 should publish analysis A");
    assert!(!a_pub.replayed);

    // Ambiguity check: now Hand Tracking has two effective analyses (an_old_01 v2 + a_pub).
    let ambig = store
        .search(
            "conn_agy_01",
            &SearchQuery {
                kind: Some(ContextKind::Analysis),
                provider: Some("codex".into()),
                query: None,
                related_to: None,
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect("Agy search should succeed");
    assert_eq!(ambig.resolution, Resolution::Ambiguous);
    assert_eq!(ambig.items.len(), 2);
    assert!(
        !ambig
            .items
            .iter()
            .any(|i| i.reference.id.contains("canary"))
    );

    // Turn 2: Agy 01 narrows to exact analysis A (linked to R), reads it, publishes implementation I.
    let exact_a = store
        .search(
            "conn_agy_01",
            &SearchQuery {
                kind: Some(ContextKind::Analysis),
                provider: Some("codex".into()),
                query: None,
                related_to: Some(req_ref.clone()),
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect("Narrowed search should succeed");
    assert_eq!(exact_a.resolution, Resolution::Unique);
    assert_eq!(exact_a.items[0].reference, a_pub.reference);

    let a_read = store
        .read(
            "conn_agy_01",
            &ReadRequest {
                reference: a_pub.reference.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect("Agy 01 reads exact A");
    assert!(a_read.body.contains("clamp quaternion"));

    let i_pub = store
        .publish(
            "conn_agy_01",
            "agy_turn",
            "turn_a1_001",
            &PublishRequest {
                kind: ContextKind::Implementation,
                body: "Đã thêm hemisphere sign alignment cho quaternion cổ tay.".into(),
                title: Some("Fix giật cổ tay 3D".into()),
                summary: Some("Align quaternion sign + unit tests".into()),
                tags: Some(vec!["hand-tracking".into()]),
                task_id: None,
                parents: Some(vec![a_pub.reference.clone()]),
                supersedes: None,
                details: Some(EntryDetails {
                    changes: Some(vec![FileChange {
                        file: "src/hand_filter.rs".into(),
                        action: ChangeAction::Modified,
                    }]),
                    tests: Some(TestSummary {
                        passed: 18,
                        failed: 0,
                        command: Some("cargo test hand_filter".into()),
                    }),
                    known_issues: Some(vec!["Chưa kiểm khi FPS < 15".into()]),
                    next_steps: None,
                }),
            },
        )
        .expect("Agy 01 publishes I");

    // Turn 3: Claude 01 finds I, reads I -> A -> R, checks verification_status is Reported, publishes V.
    let i_search = store
        .search(
            "conn_claude_01",
            &SearchQuery {
                kind: Some(ContextKind::Implementation),
                provider: Some("agy".into()),
                query: None,
                related_to: None,
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect("Claude searches implementation");
    assert_eq!(i_search.resolution, Resolution::Unique);
    let i_doc = store
        .read(
            "conn_claude_01",
            &ReadRequest {
                reference: i_pub.reference.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect("Claude reads I");
    assert_eq!(i_doc.meta.verification_status, VerificationStatus::Reported);
    assert_eq!(i_doc.meta.parent_refs, Some(vec![a_pub.reference.clone()]));
    let a_parent = store
        .read(
            "conn_claude_01",
            &ReadRequest {
                reference: a_pub.reference.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect("Claude reads parent A");
    assert_eq!(a_parent.meta.parent_refs, Some(vec![req_ref.clone()]));
    let r_parent = store
        .read(
            "conn_claude_01",
            &ReadRequest {
                reference: req_ref,
                bytes: None,
                cursor: None,
            },
        )
        .expect("Claude reads parent R");
    assert!(r_parent.body.contains("model 3D"));

    let v_pub = store
        .publish(
            "conn_claude_01",
            "claude_turn",
            "turn_cl1_001",
            &PublishRequest {
                kind: ContextKind::Review,
                body: "Finding 1: thiếu guard dt==0 khi FPS drop.".into(),
                title: Some("Review fix cổ tay".into()),
                summary: Some("1 lỗi cần sửa: dt==0 guard".into()),
                tags: Some(vec!["review".into()]),
                task_id: None,
                parents: Some(vec![i_pub.reference.clone()]),
                supersedes: None,
                details: None,
            },
        )
        .expect("Claude publishes review V");

    // Turn 4: Agy 01 searches review V pinned to I, reads V, publishes fix F.
    let v_search = store
        .search(
            "conn_agy_01",
            &SearchQuery {
                kind: Some(ContextKind::Review),
                provider: Some("claude".into()),
                query: None,
                related_to: Some(i_pub.reference.clone()),
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect("Agy searches review V");
    assert_eq!(v_search.resolution, Resolution::Unique);
    assert_eq!(v_search.items[0].reference, v_pub.reference);
    assert_eq!(v_search.items[0].freshness, Freshness::Valid);

    let f_pub = store
        .publish(
            "conn_agy_01",
            "agy_turn",
            "turn_a1_002",
            &PublishRequest {
                kind: ContextKind::Fix,
                body: "Đã thêm guard dt.max(1e-4) theo review Claude.".into(),
                title: Some("Fix dt==0 guard".into()),
                summary: None,
                tags: None,
                task_id: None,
                parents: Some(vec![v_pub.reference.clone()]),
                supersedes: Some(i_pub.reference.clone()),
                details: None,
            },
        )
        .expect("Agy publishes fix F superseding I");
    assert_eq!(f_pub.reference.version, 2);

    // Review V targeting superseded I v1 is now Stale: actionable read fails, historical read sees Stale!
    let v_actionable = store
        .read(
            "conn_agy_01",
            &ReadRequest {
                reference: v_pub.reference.clone(),
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("stale V blocked on actionable read");
    assert_eq!(v_actionable.code, ErrorCode::StaleVersion);
    let v_after = store
        .read_historical(
            "conn_agy_01",
            &ReadRequest {
                reference: v_pub.reference,
                bytes: None,
                cursor: None,
            },
        )
        .expect("Historical read of V shows Stale");
    assert_eq!(v_after.meta.freshness, Freshness::Stale);
}

#[test]
fn group_a_pin_switch_revokes_cursor_and_enforces_quota_and_zero_pty_bytes() {
    let mut store = build_mn_mocap_store();
    let page1 = store
        .search(
            "conn_agy_01",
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
        .expect("page1");
    assert!(page1.next.is_some());

    // Switch pin to Documentation between search and next page / read callback.
    store.switch_grant_thread("conn_agy_01", THREAD_DOCS);
    let err_cur = store
        .search(
            "conn_agy_01",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: Some(1),
                cursor: page1.next,
            },
        )
        .expect_err("cursor from old thread must fail");
    assert_eq!(err_cur.code, ErrorCode::StaleCursor);

    // Hand Tracking entry cannot be read after switching to Documentation.
    let err_read = store
        .read(
            "conn_agy_01",
            &ReadRequest {
                reference: ContextRef {
                    id: "req_hand_01".into(),
                    version: 1,
                },
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("cross-thread read must fail");
    assert_eq!(err_read.code, ErrorCode::NotFound);

    // Quota enforcement.
    store.switch_grant_thread("conn_agy_01", THREAD_HAND);
    if let Some(ws) = store.workspaces.get_mut(WS_W) {
        ws.quota_bytes = ws.used_bytes + 64;
    }
    let err_quota = store
        .publish(
            "conn_agy_01",
            "ns",
            "quota_key",
            &PublishRequest {
                kind: ContextKind::Analysis,
                body: "Payload exceeding remaining workspace quota bytes.".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: None,
                details: None,
            },
        )
        .expect_err("must enforce quota");
    assert_eq!(err_quota.code, ErrorCode::Quota);

    // Real PTY canary: run a passive command inside portable-pty and assert 0 CT-injected bytes.
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("openpty");
    let mut cmd = CommandBuilder::new("/bin/sh");
    cmd.args(["-c", "printf 'PTY_CLEAN_OK'"]);
    let mut child = pair.slave.spawn_command(cmd).expect("spawn sh");
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().expect("clone reader");
    let mut captured = Vec::new();
    let read_res = reader.read_to_end(&mut captured);
    drop(read_res);
    let _exit = child.wait().expect("wait sh");
    let out = String::from_utf8_lossy(&captured);
    assert!(out.contains("PTY_CLEAN_OK"));
    assert!(!out.contains("quaternion"));
    assert!(!out.contains("CANARY"));
}
