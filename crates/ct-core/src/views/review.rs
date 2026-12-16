use std::collections::BTreeMap;

use crate::config_types::{SavedReviewFileMark, SavedReviewState};
use crate::error::AppError;
use crate::views::git::{load_overview, load_working_tree_diff};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewHunk {
    pub index: usize,
    pub header: String,
    pub hash: String,
    pub lines: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewFileEntry {
    pub path: String,
    pub status_code: String,
    pub is_untracked: bool,
    pub content_hash: String,
    pub hunks: Vec<ReviewHunk>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReviewSnapshot {
    pub is_repo: bool,
    pub branch: String,
    pub files: Vec<ReviewFileEntry>,
}

pub fn load_review_snapshot(workspace_root: &str) -> Result<ReviewSnapshot, AppError> {
    let overview = load_overview(workspace_root)?;
    if !overview.is_repo {
        return Ok(ReviewSnapshot::default());
    }

    let mut unique: BTreeMap<String, (String, bool)> = BTreeMap::new();
    for item in overview.staged.into_iter().chain(overview.unstaged) {
        unique
            .entry(item.path)
            .and_modify(|(code, untracked)| {
                if !code.contains(&item.code) {
                    code.push_str(&item.code);
                }
                *untracked = *untracked || item.is_untracked;
            })
            .or_insert((item.code, item.is_untracked));
    }

    let mut files = Vec::with_capacity(unique.len());
    for (path, (status_code, is_untracked)) in unique {
        let diff = load_working_tree_diff(workspace_root, &path, is_untracked).unwrap_or_default();
        let hunks = parse_unified_hunks(&diff);
        let content_hash = fnv1a_64_hex(diff.as_bytes());
        files.push(ReviewFileEntry {
            path,
            status_code,
            is_untracked,
            content_hash,
            hunks,
        });
    }

    Ok(ReviewSnapshot {
        is_repo: true,
        branch: overview.branch,
        files,
    })
}

pub fn parse_unified_hunks(diff: &str) -> Vec<ReviewHunk> {
    let mut hunks = Vec::new();
    let mut cur_header: Option<String> = None;
    let mut cur_lines: Vec<String> = Vec::new();

    for line in diff.lines() {
        if line.starts_with("@@") {
            if let Some(header) = cur_header.take() {
                hunks.push(finish_hunk(
                    hunks.len(),
                    header,
                    std::mem::take(&mut cur_lines),
                ));
            }
            cur_header = Some(line.to_string());
        } else if cur_header.is_some() {
            cur_lines.push(line.to_string());
        }
    }
    if let Some(header) = cur_header {
        hunks.push(finish_hunk(hunks.len(), header, cur_lines));
    }
    hunks
}

fn finish_hunk(index: usize, header: String, lines: Vec<String>) -> ReviewHunk {
    let mut hasher_input = String::with_capacity(header.len() + lines.len() * 32);
    hasher_input.push_str(&header);
    for l in &lines {
        hasher_input.push('\n');
        hasher_input.push_str(l);
    }
    let hash = fnv1a_64_hex(hasher_input.as_bytes());
    ReviewHunk {
        index,
        header,
        hash,
        lines,
    }
}

pub fn reconcile_review_marks(
    files: &[ReviewFileEntry],
    saved: Option<&SavedReviewState>,
) -> SavedReviewState {
    let Some(prev) = saved else {
        return SavedReviewState::default();
    };
    let mut kept = Vec::new();
    for file in files {
        let Some(mark) = prev.files.iter().find(|m| m.path == file.path) else {
            continue;
        };
        if mark.content_hash != file.content_hash {
            continue;
        }
        let valid_hunks: Vec<String> = mark
            .reviewed_hunks
            .iter()
            .filter(|h| file.hunks.iter().any(|fh| &fh.hash == *h))
            .cloned()
            .collect();
        kept.push(SavedReviewFileMark {
            path: file.path.clone(),
            content_hash: file.content_hash.clone(),
            is_reviewed: mark.is_reviewed,
            reviewed_hunks: valid_hunks,
        });
    }
    SavedReviewState { files: kept }
}

pub fn is_file_reviewed(file: &ReviewFileEntry, marks: &SavedReviewState) -> bool {
    marks
        .files
        .iter()
        .find(|m| m.path == file.path && m.content_hash == file.content_hash)
        .is_some_and(|m| {
            m.is_reviewed
                || (!file.hunks.is_empty()
                    && file
                        .hunks
                        .iter()
                        .all(|h| m.reviewed_hunks.iter().any(|rh| rh == &h.hash)))
        })
}

pub fn is_hunk_reviewed(file: &ReviewFileEntry, hunk_hash: &str, marks: &SavedReviewState) -> bool {
    marks
        .files
        .iter()
        .find(|m| m.path == file.path && m.content_hash == file.content_hash)
        .is_some_and(|m| m.is_reviewed || m.reviewed_hunks.iter().any(|h| h == hunk_hash))
}

pub fn toggle_file_reviewed(file: &ReviewFileEntry, marks: &mut SavedReviewState) {
    let next_reviewed = !is_file_reviewed(file, marks);
    let reviewed_hunks = if next_reviewed {
        file.hunks.iter().map(|h| h.hash.clone()).collect()
    } else {
        Vec::new()
    };
    let entry = SavedReviewFileMark {
        path: file.path.clone(),
        content_hash: file.content_hash.clone(),
        is_reviewed: next_reviewed,
        reviewed_hunks,
    };
    if let Some(existing) = marks.files.iter_mut().find(|m| m.path == file.path) {
        *existing = entry;
    } else {
        marks.files.push(entry);
    }
}

pub fn toggle_hunk_reviewed(file: &ReviewFileEntry, hunk_hash: &str, marks: &mut SavedReviewState) {
    let cur = marks
        .files
        .iter()
        .find(|m| m.path == file.path && m.content_hash == file.content_hash)
        .cloned()
        .unwrap_or_else(|| SavedReviewFileMark {
            path: file.path.clone(),
            content_hash: file.content_hash.clone(),
            is_reviewed: false,
            reviewed_hunks: Vec::new(),
        });
    let mut reviewed_hunks = if cur.is_reviewed && cur.reviewed_hunks.is_empty() {
        file.hunks.iter().map(|h| h.hash.clone()).collect()
    } else {
        cur.reviewed_hunks
    };
    if let Some(pos) = reviewed_hunks.iter().position(|h| h == hunk_hash) {
        reviewed_hunks.remove(pos);
    } else {
        reviewed_hunks.push(hunk_hash.to_string());
    }
    let all_done = !file.hunks.is_empty()
        && file
            .hunks
            .iter()
            .all(|h| reviewed_hunks.iter().any(|rh| rh == &h.hash));
    let updated = SavedReviewFileMark {
        path: file.path.clone(),
        content_hash: file.content_hash.clone(),
        is_reviewed: all_done,
        reviewed_hunks,
    };
    if let Some(existing) = marks.files.iter_mut().find(|m| m.path == file.path) {
        *existing = updated;
    } else {
        marks.files.push(updated);
    }
}

pub fn build_review_summary(
    workspace_name: &str,
    snapshot: &ReviewSnapshot,
    marks: &SavedReviewState,
) -> String {
    let total = snapshot.files.len();
    let reviewed = snapshot
        .files
        .iter()
        .filter(|f| is_file_reviewed(f, marks))
        .count();
    let mut out = format!(
        "# Review Summary — {workspace_name} ({})\nReviewed: {reviewed}/{total} files\n\n",
        snapshot.branch
    );
    for file in &snapshot.files {
        let done = is_file_reviewed(file, marks);
        let h_done = file
            .hunks
            .iter()
            .filter(|h| is_hunk_reviewed(file, &h.hash, marks))
            .count();
        let box_mark = if done { "x" } else { " " };
        out.push_str(&format!(
            "- [{box_mark}] `{}` [{}] ({h_done}/{} hunks)\n",
            file.path,
            file.status_code,
            file.hunks.len()
        ));
    }
    out
}

pub fn fnv1a_64_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

#[cfg(test)]
#[path = "review_tests.rs"]
mod tests;
