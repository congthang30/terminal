use std::fs;
use std::path::Path;
use std::process::Command;

use crate::error::AppError;
pub use crate::views::git_parse::GitOverview;
use crate::views::git_parse::{
    parse_branches, parse_commits, parse_porcelain_v2, validate_branch_name, validate_commit_hash,
    validate_rel_path,
};

const MAX_DIFF_BYTES: usize = 512 * 1024;
const COMMIT_LOG_LIMIT: &str = "40";

pub fn load_overview(workspace_root: &str) -> Result<GitOverview, AppError> {
    let root = validate_workspace(workspace_root)?;
    let Ok(status_out) = run_git(root, &["status", "--porcelain=v2", "--branch", "-uall"]) else {
        return Ok(empty_non_repo());
    };

    let (branch, upstream, ahead, behind, staged, unstaged) = parse_porcelain_v2(&status_out);
    let branches_out = run_git(
        root,
        &[
            "branch",
            "--format=%(HEAD)\x1f%(refname:short)\x1f%(objectname:short)\x1f%(subject)",
        ],
    )
    .unwrap_or_default();
    let commits_out = run_git(
        root,
        &[
            "log",
            "-n",
            COMMIT_LOG_LIMIT,
            "--format=%H\x1f%h\x1f%an\x1f%ar\x1f%D\x1f%s",
        ],
    )
    .unwrap_or_default();

    Ok(GitOverview {
        is_repo: true,
        branch,
        upstream,
        ahead,
        behind,
        staged,
        unstaged,
        branches: parse_branches(&branches_out),
        commits: parse_commits(&commits_out),
    })
}

pub fn load_file_diff(
    workspace_root: &str,
    file_path: &str,
    is_staged: bool,
    is_untracked: bool,
) -> Result<String, AppError> {
    let root = validate_workspace(workspace_root)?;
    validate_rel_path(file_path)?;
    if is_untracked {
        let raw = fs::read(root.join(file_path))
            .map_err(|err| AppError::PtyIo(format!("failed to read {file_path}: {err}")))?;
        let text = String::from_utf8_lossy(&raw[..raw.len().min(MAX_DIFF_BYTES)]);
        let mut out =
            format!("diff --git a/{file_path} b/{file_path}\nnew file\n+++ b/{file_path}\n");
        for line in text.lines() {
            out.push('+');
            out.push_str(line);
            out.push('\n');
        }
        return Ok(out);
    }
    let args: Vec<&str> = if is_staged {
        vec!["diff", "--cached", "--no-color", "--", file_path]
    } else {
        vec!["diff", "--no-color", "--", file_path]
    };
    Ok(truncate_diff(run_git(root, &args)?))
}

pub fn load_working_tree_diff(
    workspace_root: &str,
    file_path: &str,
    is_untracked: bool,
) -> Result<String, AppError> {
    let root = validate_workspace(workspace_root)?;
    validate_rel_path(file_path)?;
    if is_untracked {
        let raw = fs::read(root.join(file_path))
            .map_err(|err| AppError::PtyIo(format!("failed to read {file_path}: {err}")))?;
        let text = String::from_utf8_lossy(&raw[..raw.len().min(MAX_DIFF_BYTES)]);
        let line_count = text.lines().count();
        let mut out = format!(
            "diff --git a/{file_path} b/{file_path}\nnew file\n--- /dev/null\n+++ b/{file_path}\n@@ -0,0 +1,{line_count} @@\n"
        );
        for line in text.lines() {
            out.push('+');
            out.push_str(line);
            out.push('\n');
        }
        return Ok(out);
    }
    if let Ok(diff) = run_git(root, &["diff", "HEAD", "--no-color", "--", file_path])
        && !diff.is_empty()
    {
        return Ok(truncate_diff(diff));
    }
    let staged =
        run_git(root, &["diff", "--cached", "--no-color", "--", file_path]).unwrap_or_default();
    let unstaged = run_git(root, &["diff", "--no-color", "--", file_path]).unwrap_or_default();
    Ok(truncate_diff(format!("{staged}{unstaged}")))
}

pub fn load_commit_diff(workspace_root: &str, commit_hash: &str) -> Result<String, AppError> {
    let root = validate_workspace(workspace_root)?;
    validate_commit_hash(commit_hash)?;
    let diff = run_git(
        root,
        &["show", "--no-color", "--stat", "--patch", commit_hash],
    )?;
    Ok(truncate_diff(diff))
}

pub fn stage_toggle(
    workspace_root: &str,
    file_path: &str,
    should_stage: bool,
) -> Result<(), AppError> {
    let root = validate_workspace(workspace_root)?;
    validate_rel_path(file_path)?;
    if should_stage {
        run_git(root, &["add", "--", file_path])?;
        return Ok(());
    }
    if run_git(root, &["restore", "--staged", "--", file_path]).is_err() {
        run_git(root, &["reset", "HEAD", "--", file_path])?;
    }
    Ok(())
}

pub fn commit_staged(workspace_root: &str, message: &str) -> Result<String, AppError> {
    let root = validate_workspace(workspace_root)?;
    let trimmed = message.trim();
    if trimmed.is_empty() {
        return Err(AppError::Validation(
            "commit message cannot be empty".to_string(),
        ));
    }
    let output = run_git(root, &["commit", "-m", trimmed])?;
    Ok(output.lines().next().unwrap_or("Committed").to_string())
}

pub fn checkout_branch(workspace_root: &str, branch: &str) -> Result<(), AppError> {
    let root = validate_workspace(workspace_root)?;
    validate_branch_name(branch)?;
    run_git(root, &["checkout", branch])?;
    Ok(())
}

pub fn run_sync(workspace_root: &str, action: &str) -> Result<String, AppError> {
    let root = validate_workspace(workspace_root)?;
    let args: &[&str] = match action {
        "fetch" => &["fetch", "--prune"],
        "pull" => &["pull", "--ff-only"],
        "push" => &["push"],
        other => {
            return Err(AppError::Validation(format!(
                "unsupported git sync action: {other}"
            )));
        }
    };
    let output = run_git(root, args)?;
    let first_line = output.lines().next().unwrap_or("Done").trim();
    Ok(if first_line.is_empty() {
        format!("git {action} completed")
    } else {
        first_line.to_string()
    })
}

fn run_git(root: &Path, args: &[&str]) -> Result<String, AppError> {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|err| AppError::PtyIo(format!("failed to invoke git: {err}")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(AppError::PtyIo(if stderr.is_empty() {
            "git command failed".to_string()
        } else {
            stderr
        }));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn empty_non_repo() -> GitOverview {
    GitOverview {
        is_repo: false,
        branch: String::new(),
        upstream: None,
        ahead: 0,
        behind: 0,
        staged: Vec::new(),
        unstaged: Vec::new(),
        branches: Vec::new(),
        commits: Vec::new(),
    }
}

fn validate_workspace(root: &str) -> Result<&Path, AppError> {
    let path = Path::new(root);
    if !path.is_dir() {
        return Err(AppError::Validation(format!(
            "invalid git workspace directory: {root}"
        )));
    }
    Ok(path)
}

fn truncate_diff(mut diff: String) -> String {
    if diff.len() > MAX_DIFF_BYTES {
        let mut idx = MAX_DIFF_BYTES;
        while !diff.is_char_boundary(idx) && idx > 0 {
            idx -= 1;
        }
        diff.truncate(idx);
        diff.push_str("\n... (diff truncated at 512 KB)\n");
    }
    diff
}
