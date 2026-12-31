use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::context::digest::sha256_hex;
use crate::context::error::ContextError;
use crate::context::git_evidence::{GitRepoIdentity, probe_git_identity, run_git_readonly};
use crate::context::identity::generate_opaque_id;
use crate::context::safety::{check_no_secrets, sanitize_plain_text, validate_safe_rel_path};

pub const MAX_SNAPSHOT_DIFF_BYTES: usize = 64 * 1024;
const MAX_HASHED_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileManifestEntry {
    pub path: String,
    pub status: String,
    pub is_staged: bool,
    pub is_unstaged: bool,
    pub is_untracked: bool,
    pub sha256_hex: Option<String>,
    pub byte_len: u64,
    pub is_symlink: bool,
    pub is_unreadable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SnapshotTestEvidence {
    pub command: String,
    pub exit_code: i32,
    pub duration_ms: u64,
    pub passed: Option<i32>,
    pub failed: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvidenceSnapshot {
    pub snapshot_id: String,
    pub repo: GitRepoIdentity,
    pub captured_ms: i64,
    pub files: Vec<FileManifestEntry>,
    pub diff_excerpt: String,
    pub is_diff_truncated: bool,
    pub is_incomplete: bool,
    pub is_unstable: bool,
    pub test_evidence: Option<SnapshotTestEvidence>,
    pub fingerprint_sha256: String,
}

pub fn capture_git_snapshot(
    root: &Path,
    captured_ms: i64,
    test_evidence: Option<SnapshotTestEvidence>,
) -> Result<EvidenceSnapshot, ContextError> {
    let repo = probe_git_identity(root)?;
    let snapshot_id = generate_opaque_id("snp", 10)?;
    if !repo.is_git_repo {
        return capture_non_git_snapshot(root, repo, snapshot_id, captured_ms, test_evidence);
    }

    let pre_status = run_git_readonly(root, &["status", "--porcelain=v1", "-z", "-uall"])?;
    let mut is_incomplete = false;
    let worktree_base = Path::new(&repo.worktree_root);
    let files = parse_status_manifest(worktree_base, &pre_status, &mut is_incomplete);
    let (diff_excerpt, is_diff_truncated) =
        capture_bounded_diff(worktree_base, repo.is_unborn, &mut is_incomplete);
    let post_status =
        run_git_readonly(root, &["status", "--porcelain=v1", "-z", "-uall"]).unwrap_or_default();
    let is_unstable = pre_status != post_status;
    let fingerprint_sha256 = compute_snapshot_fingerprint(&repo, &files);

    Ok(EvidenceSnapshot {
        snapshot_id,
        repo,
        captured_ms,
        files,
        diff_excerpt,
        is_diff_truncated,
        is_incomplete,
        is_unstable,
        test_evidence,
        fingerprint_sha256,
    })
}

fn capture_non_git_snapshot(
    root: &Path,
    repo: GitRepoIdentity,
    snapshot_id: String,
    captured_ms: i64,
    test_evidence: Option<SnapshotTestEvidence>,
) -> Result<EvidenceSnapshot, ContextError> {
    let mut files = Vec::new();
    let mut is_incomplete = false;
    if let Ok(entries) = fs::read_dir(root) {
        for entry in entries.flatten().take(64) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if validate_safe_rel_path(&name).is_err() {
                is_incomplete = true;
                continue;
            }
            if let Ok(meta) = fs::symlink_metadata(entry.path()) {
                if meta.file_type().is_symlink() {
                    is_incomplete = true;
                    continue;
                }
                if meta.is_file() {
                    let hash = hash_regular_file(&entry.path(), meta.len(), &mut is_incomplete);
                    files.push(FileManifestEntry {
                        path: name,
                        status: "F".into(),
                        is_staged: false,
                        is_unstaged: false,
                        is_untracked: true,
                        sha256_hex: hash,
                        byte_len: meta.len(),
                        is_symlink: false,
                        is_unreadable: false,
                    });
                }
            }
        }
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    let fingerprint_sha256 = compute_snapshot_fingerprint(&repo, &files);
    Ok(EvidenceSnapshot {
        snapshot_id,
        repo,
        captured_ms,
        files,
        diff_excerpt: String::new(),
        is_diff_truncated: false,
        is_incomplete,
        is_unstable: false,
        test_evidence,
        fingerprint_sha256,
    })
}

fn parse_status_manifest(
    root: &Path,
    raw: &[u8],
    is_incomplete: &mut bool,
) -> Vec<FileManifestEntry> {
    let mut out = Vec::new();
    let mut iter = raw.split(|&b| b == 0).filter(|s| !s.is_empty());
    while let Some(rec) = iter.next() {
        if rec.len() < 4 {
            continue;
        }
        let x = rec[0] as char;
        let y = rec[1] as char;
        if matches!(x, 'U' | 'A' | 'D') && y == 'U' || x == 'U' {
            *is_incomplete = true;
        }
        let path = String::from_utf8_lossy(&rec[3..]).into_owned();
        if matches!(x, 'R' | 'C') {
            let _ = iter.next();
        }
        if validate_safe_rel_path(&path).is_err() {
            *is_incomplete = true;
            continue;
        }
        let full = root.join(&path);
        let (sha256_hex, byte_len, is_symlink, is_unreadable) =
            inspect_file_entry(&full, is_incomplete);
        out.push(FileManifestEntry {
            path,
            status: format!("{x}{y}"),
            is_staged: x != ' ' && x != '?',
            is_unstaged: y != ' ' && y != '?',
            is_untracked: x == '?' && y == '?',
            sha256_hex,
            byte_len,
            is_symlink,
            is_unreadable,
        });
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

fn inspect_file_entry(full: &Path, is_incomplete: &mut bool) -> (Option<String>, u64, bool, bool) {
    let Ok(meta) = fs::symlink_metadata(full) else {
        return (None, 0, false, false);
    };
    if meta.file_type().is_symlink() {
        *is_incomplete = true;
        return (None, 0, true, false);
    }
    if meta.is_dir() {
        *is_incomplete = true;
        return (None, 0, false, false);
    }
    let hash = hash_regular_file(full, meta.len(), is_incomplete);
    let unreadable = hash.is_none();
    (hash, meta.len(), false, unreadable)
}

fn hash_regular_file(path: &Path, len: u64, is_incomplete: &mut bool) -> Option<String> {
    if len > MAX_HASHED_FILE_BYTES {
        *is_incomplete = true;
        return None;
    }
    match fs::read(path) {
        Ok(bytes) => Some(sha256_hex(&bytes)),
        Err(_) => {
            *is_incomplete = true;
            None
        }
    }
}

fn capture_bounded_diff(root: &Path, is_unborn: bool, is_incomplete: &mut bool) -> (String, bool) {
    let raw = if is_unborn {
        run_git_readonly(
            root,
            &[
                "diff",
                "--cached",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
            ],
        )
    } else {
        run_git_readonly(
            root,
            &[
                "diff",
                "HEAD",
                "--no-ext-diff",
                "--no-textconv",
                "--no-color",
            ],
        )
    }
    .unwrap_or_default();
    let (excerpt_raw, truncated) = if raw.len() <= MAX_SNAPSHOT_DIFF_BYTES {
        (String::from_utf8_lossy(&raw).into_owned(), false)
    } else {
        (
            String::from_utf8_lossy(&raw[..MAX_SNAPSHOT_DIFF_BYTES]).into_owned(),
            true,
        )
    };
    let clean = sanitize_plain_text(&excerpt_raw);
    if check_no_secrets(&excerpt_raw).is_err() || check_no_secrets(&clean).is_err() {
        *is_incomplete = true;
        return (
            "[redacted: potential secret pattern detected in diff]".to_string(),
            true,
        );
    }
    (clean, truncated)
}

fn compute_snapshot_fingerprint(repo: &GitRepoIdentity, files: &[FileManifestEntry]) -> String {
    let mut acc = String::new();
    acc.push_str(repo.branch.as_deref().unwrap_or("DETACHED"));
    acc.push('|');
    acc.push_str(repo.base_commit.as_deref().unwrap_or("UNBORN"));
    for f in files {
        acc.push('\n');
        acc.push_str(&f.path);
        acc.push(':');
        acc.push_str(&f.status);
        acc.push(':');
        acc.push_str(f.sha256_hex.as_deref().unwrap_or("NONE"));
    }
    sha256_hex(acc.as_bytes())
}
