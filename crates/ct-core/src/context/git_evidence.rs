use std::path::Path;
use std::process::Command;

use serde::{Deserialize, Serialize};

use crate::context::error::ContextError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GitRepoIdentity {
    pub is_git_repo: bool,
    pub common_dir: Option<String>,
    pub worktree_root: String,
    pub branch: Option<String>,
    pub base_commit: Option<String>,
    pub is_detached: bool,
    pub is_unborn: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorktreeInfo {
    pub path: String,
    pub head_commit: Option<String>,
    pub branch: Option<String>,
    pub is_bare: bool,
}

pub fn run_git_readonly(root: &Path, args: &[&str]) -> Result<Vec<u8>, ContextError> {
    let output = Command::new("git")
        .arg("--no-optional-locks")
        .arg("-c")
        .arg("diff.external=")
        .arg("-c")
        .arg("core.fsmonitor=false")
        .arg("-c")
        .arg("core.quotePath=false")
        .args(args)
        .current_dir(root)
        .output()
        .map_err(|_| ContextError::invalid("git command failed to execute"))?;
    if !output.status.success() {
        return Err(ContextError::invalid("git read-only probe returned error"));
    }
    Ok(output.stdout)
}

pub fn probe_git_identity(root: &Path) -> Result<GitRepoIdentity, ContextError> {
    let canonical_root = std::fs::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .to_string_lossy()
        .into_owned();
    let Ok(top_raw) = run_git_readonly(root, &["rev-parse", "--show-toplevel"]) else {
        return Ok(GitRepoIdentity {
            is_git_repo: false,
            common_dir: None,
            worktree_root: canonical_root,
            branch: None,
            base_commit: None,
            is_detached: false,
            is_unborn: false,
        });
    };
    let worktree_root = String::from_utf8_lossy(&top_raw).trim().to_string();
    let common_dir = run_git_readonly(root, &["rev-parse", "--git-common-dir"])
        .ok()
        .map(|b| String::from_utf8_lossy(&b).trim().to_string());
    let base_commit = run_git_readonly(root, &["rev-parse", "--verify", "HEAD"])
        .ok()
        .map(|b| String::from_utf8_lossy(&b).trim().to_string())
        .filter(|s| !s.is_empty());
    let is_unborn = base_commit.is_none();
    let branch_opt = run_git_readonly(root, &["symbolic-ref", "--quiet", "--short", "HEAD"])
        .ok()
        .map(|b| String::from_utf8_lossy(&b).trim().to_string())
        .filter(|s| !s.is_empty());
    let is_detached = !is_unborn && branch_opt.is_none();
    Ok(GitRepoIdentity {
        is_git_repo: true,
        common_dir,
        worktree_root,
        branch: branch_opt,
        base_commit,
        is_detached,
        is_unborn,
    })
}

pub fn list_existing_worktrees(root: &Path) -> Result<Vec<WorktreeInfo>, ContextError> {
    let Ok(raw) = run_git_readonly(root, &["worktree", "list", "--porcelain"]) else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8_lossy(&raw);
    let mut out = Vec::new();
    let mut current: Option<WorktreeInfo> = None;
    for line in text.lines() {
        if let Some(path) = line.strip_prefix("worktree ") {
            if let Some(done) = current.take() {
                out.push(done);
            }
            current = Some(WorktreeInfo {
                path: path.trim().to_string(),
                head_commit: None,
                branch: None,
                is_bare: false,
            });
        } else if let Some(ref mut wt) = current {
            if let Some(head) = line.strip_prefix("HEAD ") {
                wt.head_commit = Some(head.trim().to_string());
            } else if let Some(branch) = line.strip_prefix("branch ") {
                wt.branch = Some(
                    branch
                        .trim()
                        .strip_prefix("refs/heads/")
                        .unwrap_or(branch.trim())
                        .to_string(),
                );
            } else if line.trim() == "bare" {
                wt.is_bare = true;
            }
        }
    }
    if let Some(done) = current {
        out.push(done);
    }
    Ok(out)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotDelta {
    pub baseline_id: String,
    pub post_id: String,
    pub changed_files: Vec<String>,
    pub added_files: Vec<String>,
    pub removed_files: Vec<String>,
    pub baseline_dirty_overlap: Vec<String>,
    pub attribution_note: String,
}

pub fn compute_snapshot_delta(
    baseline: &crate::context::snapshot::EvidenceSnapshot,
    post: &crate::context::snapshot::EvidenceSnapshot,
) -> SnapshotDelta {
    use std::collections::BTreeMap;
    let base_map: BTreeMap<&str, Option<&str>> = baseline
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.sha256_hex.as_deref()))
        .collect();
    let post_map: BTreeMap<&str, Option<&str>> = post
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.sha256_hex.as_deref()))
        .collect();
    let mut added_files = Vec::new();
    let mut changed_files = Vec::new();
    let mut removed_files = Vec::new();
    let mut baseline_dirty_overlap = Vec::new();
    for (&path, &post_hash) in &post_map {
        match base_map.get(path) {
            None => added_files.push(path.to_string()),
            Some(&base_hash) => {
                baseline_dirty_overlap.push(path.to_string());
                if base_hash != post_hash {
                    changed_files.push(path.to_string());
                }
            }
        }
    }
    for &path in base_map.keys() {
        if !post_map.contains_key(path) {
            removed_files.push(path.to_string());
        }
    }
    SnapshotDelta {
        baseline_id: baseline.snapshot_id.clone(),
        post_id: post.snapshot_id.clone(),
        changed_files,
        added_files,
        removed_files,
        baseline_dirty_overlap,
        attribution_note:
            "Observed working-tree delta in interval; does not prove single-agent authorship."
                .into(),
    }
}

pub fn is_review_stale_against_snapshot(
    pinned: &crate::context::snapshot::EvidenceSnapshot,
    current: &crate::context::snapshot::EvidenceSnapshot,
) -> bool {
    pinned.repo.branch != current.repo.branch
        || pinned.repo.base_commit != current.repo.base_commit
        || pinned.fingerprint_sha256 != current.fingerprint_sha256
}
