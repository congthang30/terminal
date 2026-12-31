#![allow(clippy::expect_used, reason = "privacy canary E2E assertions")]

mod common;

use ct_core::context::{
    Actor, AuthorizationMode, CreateTaskInput, DEFAULT_TASK_OFFER_TTL_MS, EntryKind,
    OperationIdentity, SharedStateRuntime, TaskPriority, WorkspaceId,
};
use serde_json::json;

use common::{McpChild, PairTarget, err_code, pair_and_approve, simple_publish};

#[test]
fn scenarios_b_and_l_same_provider_isolation_draft_hiding_and_zero_canary_leakage() {
    let tmp = tempfile::tempdir().expect("tmp");
    let sock = tmp.path().join("run").join("bootstrap.sock");
    let db_a = tmp.path().join("ws_a").join("context.sqlite");
    let db_b = tmp.path().join("ws_b").join("context.sqlite");
    let ws_a = WorkspaceId::parse("ws_canary_a").expect("ws_a");
    let ws_b = WorkspaceId::parse("ws_canary_b").expect("ws_b");
    let host = SharedStateRuntime::new(sock.clone()).expect("host");
    host.enable_workspace(&ws_a, &db_a).expect("en a");
    host.enable_workspace(&ws_b, &db_b).expect("en b");

    let (thr_hand, thr_face, deleted_id, v1_id) = host
        .run_on_workspace(&ws_a, &db_a, 1024, |s| {
            let h = s.create_thread("Hand Tracking")?;
            let f = s.create_thread("Face Rigging")?;
            let human = Actor::human("User");
            let op1 = OperationIdentity::mint_manual()?;
            s.publish(
                &human,
                &op1,
                simple_publish(
                    f.id.clone(),
                    EntryKind::Analysis,
                    "Face",
                    "CANARY_THR_FACE_991",
                    None,
                ),
            )?;
            let op2 = OperationIdentity::mint_manual()?;
            let del = s.publish(
                &human,
                &op2,
                simple_publish(
                    h.id.clone(),
                    EntryKind::Decision,
                    "Temp",
                    "CANARY_DELETED_ENTRY_772",
                    None,
                ),
            )?;
            s.delete_entry(&human, &h.id, &del.entry_ref.id)?;
            let op3 = OperationIdentity::mint_manual()?;
            let v1 = s.publish(
                &human,
                &op3,
                simple_publish(
                    h.id.clone(),
                    EntryKind::Analysis,
                    "Versioned",
                    "CANARY_SUPERSEDED_V1_663",
                    None,
                ),
            )?;
            let op4 = OperationIdentity::mint_manual()?;
            s.publish(
                &human,
                &op4,
                simple_publish(
                    h.id.clone(),
                    EntryKind::Analysis,
                    "Versioned v2",
                    "Clean v2 analysis without old canary.",
                    Some(v1.entry_ref.clone()),
                ),
            )?;
            s.create_task_draft(CreateTaskInput {
                thread_id: h.id.clone(),
                parent_task_id: None,
                dedupe_key: None,
                source_principal: "human".into(),
                target_principal: "codex-01".into(),
                target_instance: None,
                description: "CANARY_UNPUBLISHED_DRAFT_554".into(),
                priority: TaskPriority::Normal,
                context_refs: Vec::new(),
                artifact_refs: Vec::new(),
                expected_output: None,
                acceptance_criteria: None,
                offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
            })?;
            Ok((h.id, f.id, del.entry_ref.id, v1.entry_ref.id))
        })
        .expect("seed ws_a");

    host.run_on_workspace(&ws_b, &db_b, 512, |s| {
        let tb = s.create_thread("Beta")?;
        let op = OperationIdentity::mint_manual()?;
        s.publish(
            &Actor::human("User"),
            &op,
            simple_publish(
                tb.id,
                EntryKind::Analysis,
                "Beta",
                "CANARY_WS_BETA_880",
                None,
            ),
        )?;
        Ok(())
    })
    .expect("seed ws_b");

    // Scenario B: Two same-provider Codex instances in same workspace on different threads.
    host.open_pairing_window().expect("pair");
    let mut codex_hand = McpChild::spawn(&sock, false, "codex");
    codex_hand.init();
    pair_and_approve(
        &PairTarget {
            host: &host,
            ws: &ws_a,
            db: &db_a,
            tid: &thr_hand,
        },
        &mut codex_hand,
        AuthorizationMode::ExplicitUserThreadWrite,
        "codex",
        "Codex 01",
    );

    let mut codex_face = McpChild::spawn(&sock, false, "codex");
    codex_face.init();
    pair_and_approve(
        &PairTarget {
            host: &host,
            ws: &ws_a,
            db: &db_a,
            tid: &thr_face,
        },
        &mut codex_face,
        AuthorizationMode::ExplicitUserThreadWrite,
        "codex",
        "Codex 02",
    );

    let srch = codex_hand.call("context_search", json!({"limit": 20}));
    let tasks = codex_hand.call("context_task_list", json!({}));
    let read_del = codex_hand.call(
        "context_read",
        json!({"ref": {"id": deleted_id.as_str(), "version": 1}}),
    );
    let read_v1 = codex_hand.call(
        "context_read",
        json!({"ref": {"id": v1_id.as_str(), "version": 1}}),
    );
    assert_eq!(err_code(&read_del), "GONE");
    assert_eq!(err_code(&read_v1), "STALE_VERSION");

    let md_path = tmp.path().join("export_hand.md");
    let md_p = md_path.clone();
    let thr_h_c = thr_hand.clone();
    let summary_txt = host
        .run_on_workspace(&ws_a, &db_a, 1024, move |s| {
            let sum = s.generate_thread_summary(&Actor::human("User"), &thr_h_c)?;
            s.export_thread_markdown(&Actor::human("User"), &thr_h_c, &md_p)?;
            Ok(sum.render_plain_text(4096).0)
        })
        .expect("summary & export");
    let exported_md = std::fs::read_to_string(&md_path).expect("read md");

    let stderr_hand = codex_hand.close_and_read_stderr();
    let stderr_face = codex_face.close_and_read_stderr();
    let surface = format!(
        "{srch}\n{tasks}\n{read_del}\n{read_v1}\n{summary_txt}\n{exported_md}\n{stderr_hand}"
    );
    for canary in [
        "CANARY_WS_BETA_880",
        "CANARY_THR_FACE_991",
        "CANARY_DELETED_ENTRY_772",
        "CANARY_SUPERSEDED_V1_663",
        "CANARY_UNPUBLISHED_DRAFT_554",
    ] {
        assert!(
            !surface.contains(canary),
            "unauthorized canary {canary} leaked into Hand Tracking surfaces!"
        );
    }
    assert!(!stderr_face.contains("CANARY_WS_BETA_880"));
    host.shutdown();
}
