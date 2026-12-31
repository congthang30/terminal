#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::fs;
use std::path::Path;
use std::process::Command;

use ct_core::context::{
    AcquireClaimInput, ContextClock, ContextStore, StoreConfig, WorkspaceId, capture_git_snapshot,
    compute_snapshot_delta, is_review_stale_against_snapshot, list_existing_worktrees,
    probe_git_identity,
};

fn git(root: &Path, args: &[&str]) {
    let out = Command::new("git")
        .args(args)
        .current_dir(root)
        .env("GIT_AUTHOR_NAME", "CT Test")
        .env("GIT_AUTHOR_EMAIL", "test@ct-terminal.local")
        .env("GIT_COMMITTER_NAME", "CT Test")
        .env("GIT_COMMITTER_EMAIL", "test@ct-terminal.local")
        .output()
        .expect("run git");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn git_snapshot_preserves_dirty_state_detects_branch_switch_and_never_mutates_repo() {
    let tmp = tempfile::tempdir().expect("tmp");
    let repo_dir = tmp.path().join("repo");
    fs::create_dir_all(&repo_dir).expect("mkdir");
    git(&repo_dir, &["init", "-b", "main"]);

    // Unborn repository handled cleanly without panic.
    let unborn_id = probe_git_identity(&repo_dir).expect("unborn");
    assert!(unborn_id.is_git_repo && unborn_id.is_unborn && unborn_id.base_commit.is_none());

    fs::write(repo_dir.join("hand.rs"), "pub fn smooth() -> f32 { 1.0 }\n").expect("write");
    git(&repo_dir, &["add", "hand.rs"]);
    git(&repo_dir, &["commit", "-m", "initial"]);

    // User already has a dirty untracked note + staged edit before agent starts.
    fs::write(repo_dir.join("user_notes.txt"), "do not touch\n").expect("note");
    let baseline = capture_git_snapshot(&repo_dir, 1000, None).expect("baseline");
    assert!(baseline.repo.is_git_repo && !baseline.repo.is_unborn);
    assert_eq!(baseline.repo.branch.as_deref(), Some("main"));
    assert_eq!(baseline.files.len(), 1);
    assert!(baseline.files[0].is_untracked);

    // Agent edits hand.rs; post snapshot computes delta while preserving user's dirty file.
    fs::write(repo_dir.join("hand.rs"), "pub fn smooth() -> f32 { 2.0 }\n").expect("edit");
    let post = capture_git_snapshot(&repo_dir, 2000, None).expect("post");
    let delta = compute_snapshot_delta(&baseline, &post);
    assert!(delta.added_files.contains(&"hand.rs".to_string()));
    assert!(
        delta
            .baseline_dirty_overlap
            .contains(&"user_notes.txt".to_string())
    );
    assert!(!is_review_stale_against_snapshot(&post, &post));

    // Branch switch during review (#49) invalidates review snapshot immediately!
    git(&repo_dir, &["checkout", "-b", "feature/alt"]);
    let after_branch = capture_git_snapshot(&repo_dir, 3000, None).expect("after branch");
    assert!(is_review_stale_against_snapshot(&post, &after_branch));

    // Detached HEAD & worktrees list work read-only.
    let wts = list_existing_worktrees(&repo_dir).expect("worktrees");
    assert_eq!(wts.len(), 1);
    assert_eq!(
        fs::read_to_string(repo_dir.join("user_notes.txt")).expect("preserved"),
        "do not touch\n"
    );
}

#[test]
fn non_git_workspace_and_advisory_file_claims_conflict_and_expiry() {
    let tmp = tempfile::tempdir().expect("tmp");
    let plain_dir = tmp.path().join("plain");
    fs::create_dir_all(&plain_dir).expect("mkdir");
    fs::write(plain_dir.join("app.rs"), "fn main() {}\n").expect("write");
    let snap = capture_git_snapshot(&plain_dir, 500, None).expect("non-git snap");
    assert!(!snap.repo.is_git_repo);
    assert_eq!(snap.files.len(), 1);

    let clock = ContextClock::fake(10_000);
    let mut cfg = StoreConfig::for_app(WorkspaceId::parse("ws_ev_01").expect("ws"));
    cfg.clock = clock.clone();
    let mut store = ContextStore::open_in_memory(cfg).expect("store");
    let thread = store.create_thread("Evidence").expect("thread");

    store.record_snapshot(&thread.id, &snap).expect("record");
    assert_eq!(store.list_snapshots(&thread.id).expect("list").len(), 1);

    // Agy acquires advisory claim on src/hand.rs.
    let c1 = store
        .acquire_file_claim(AcquireClaimInput {
            thread_id: thread.id.clone(),
            worktree_key: "/repo".into(),
            rel_path: "src/hand.rs".into(),
            owner_principal: "agy-01".into(),
            task_id: None,
            ttl_ms: 60_000,
        })
        .expect("acquire")
        .expect("claim ok");
    assert!(c1.advisory_note.contains("Advisory"));

    // Codex trying to claim same path (different case!) gets ClaimConflictWarning.
    let conflict = store
        .acquire_file_claim(AcquireClaimInput {
            thread_id: thread.id.clone(),
            worktree_key: "/repo".into(),
            rel_path: "src/Hand.rs".into(),
            owner_principal: "codex-01".into(),
            task_id: None,
            ttl_ms: 60_000,
        })
        .expect("check");
    assert!(conflict.is_err());

    // After lease expires, Codex can acquire cleanly with incremented fencing_epoch.
    clock.advance_ms(61_000);
    let c2 = store
        .acquire_file_claim(AcquireClaimInput {
            thread_id: thread.id,
            worktree_key: "/repo".into(),
            rel_path: "src/hand.rs".into(),
            owner_principal: "codex-01".into(),
            task_id: None,
            ttl_ms: 60_000,
        })
        .expect("reacquire")
        .expect("ok after expiry");
    assert!(c2.fencing_epoch > c1.fencing_epoch);
    assert!(store.release_file_claim(&c2.id).expect("release"));
    assert!(
        store
            .list_active_claims("/repo")
            .expect("active")
            .is_empty()
    );
}
