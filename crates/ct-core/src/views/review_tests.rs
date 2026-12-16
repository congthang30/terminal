use super::*;
use crate::config_types::SessionState;

fn sample_file(diff: &str) -> ReviewFileEntry {
    ReviewFileEntry {
        path: "src/lib.rs".into(),
        status_code: "M".into(),
        is_untracked: false,
        content_hash: fnv1a_64_hex(diff.as_bytes()),
        hunks: parse_unified_hunks(diff),
    }
}

#[test]
fn parses_hunks_tracks_marks_and_invalidates_on_hash_change() {
    let diff_v1 = "diff --git a/src/lib.rs b/src/lib.rs\n@@ -1,2 +1,3 @@\n+line a\n ctx\n@@ -10,2 +11,3 @@\n-old\n+new\n";
    let file_v1 = sample_file(diff_v1);
    assert_eq!(file_v1.hunks.len(), 2);

    let mut marks = SavedReviewState::default();
    toggle_hunk_reviewed(&file_v1, &file_v1.hunks[0].hash, &mut marks);
    assert!(!is_file_reviewed(&file_v1, &marks));
    toggle_hunk_reviewed(&file_v1, &file_v1.hunks[1].hash, &mut marks);
    assert!(is_file_reviewed(&file_v1, &marks));

    let snap = ReviewSnapshot {
        is_repo: true,
        branch: "main".into(),
        files: vec![file_v1],
    };
    let summary = build_review_summary("Demo", &snap, &marks);
    assert!(summary.contains("Reviewed: 1/1 files"));
    assert!(summary.contains("- [x] `src/lib.rs`"));

    let file_v2 = sample_file("diff --git a/src/lib.rs b/src/lib.rs\n@@ -1,2 +1,3 @@\n+changed\n");
    let reconciled = reconcile_review_marks(std::slice::from_ref(&file_v2), Some(&marks));
    assert!(!is_file_reviewed(&file_v2, &reconciled));
    assert!(reconciled.files.is_empty());
}

#[test]
fn review_marks_roundtrip_inside_session_toml() {
    let mut sess = SessionState::from_config(&crate::config_types::AppConfig::default());
    let file = sample_file("@@ -1,1 +1,2 @@\n+hi\n");
    let mut marks = SavedReviewState::default();
    toggle_file_reviewed(&file, &mut marks);
    sess.review = Some(marks.clone());

    let encoded = toml::to_string_pretty(&sess).unwrap();
    let decoded: SessionState = toml::from_str(&encoded).unwrap();
    assert_eq!(decoded.review, Some(marks));
}
