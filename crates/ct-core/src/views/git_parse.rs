use serde::Serialize;

use crate::error::AppError;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitFileChange {
    pub path: String,
    pub code: String,
    pub is_staged: bool,
    pub is_untracked: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitBranchItem {
    pub name: String,
    pub is_current: bool,
    pub short_hash: String,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitCommitItem {
    pub hash: String,
    pub short_hash: String,
    pub author: String,
    pub relative_date: String,
    pub refs: String,
    pub subject: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GitOverview {
    pub is_repo: bool,
    pub branch: String,
    pub upstream: Option<String>,
    pub ahead: u32,
    pub behind: u32,
    pub staged: Vec<GitFileChange>,
    pub unstaged: Vec<GitFileChange>,
    pub branches: Vec<GitBranchItem>,
    pub commits: Vec<GitCommitItem>,
}

pub type PorcelainTuple = (
    String,
    Option<String>,
    u32,
    u32,
    Vec<GitFileChange>,
    Vec<GitFileChange>,
);

pub fn parse_porcelain_v2(output: &str) -> PorcelainTuple {
    let mut branch = "HEAD".to_string();
    let mut upstream = None;
    let mut ahead = 0u32;
    let mut behind = 0u32;
    let mut staged = Vec::new();
    let mut unstaged = Vec::new();

    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("# branch.head ") {
            branch = rest.trim().to_string();
        } else if let Some(rest) = line.strip_prefix("# branch.upstream ") {
            upstream = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("# branch.ab ") {
            let mut parts = rest.split_whitespace();
            if let Some(a) = parts.next().and_then(|v| v.strip_prefix('+')) {
                ahead = a.parse().unwrap_or(0);
            }
            if let Some(b) = parts.next().and_then(|v| v.strip_prefix('-')) {
                behind = b.parse().unwrap_or(0);
            }
        } else if let Some(path) = line.strip_prefix("? ") {
            unstaged.push(GitFileChange {
                path: path.to_string(),
                code: "?".to_string(),
                is_staged: false,
                is_untracked: true,
            });
        } else if line.starts_with("1 ") || line.starts_with("2 ") {
            parse_tracked_entry(line, &mut staged, &mut unstaged);
        }
    }
    (branch, upstream, ahead, behind, staged, unstaged)
}

fn parse_tracked_entry(
    line: &str,
    staged: &mut Vec<GitFileChange>,
    unstaged: &mut Vec<GitFileChange>,
) {
    let is_rename = line.starts_with("2 ");
    let field_count = if is_rename { 10 } else { 9 };
    let parts: Vec<&str> = line.splitn(field_count, ' ').collect();
    let Some(xy) = parts.get(1) else { return };
    let Some(raw_path) = parts.get(field_count - 1) else {
        return;
    };
    let path = raw_path.split('\t').next().unwrap_or(raw_path).to_string();
    let mut chars = xy.chars();
    let x = chars.next().unwrap_or('.');
    let y = chars.next().unwrap_or('.');

    if x != '.' {
        staged.push(GitFileChange {
            path: path.clone(),
            code: x.to_string(),
            is_staged: true,
            is_untracked: false,
        });
    }
    if y != '.' {
        unstaged.push(GitFileChange {
            path,
            code: y.to_string(),
            is_staged: false,
            is_untracked: false,
        });
    }
}

pub fn parse_branches(output: &str) -> Vec<GitBranchItem> {
    output
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.splitn(4, '\x1f').collect();
            Some(GitBranchItem {
                is_current: *parts.first()? == "*",
                name: (*parts.get(1)?).to_string(),
                short_hash: (*parts.get(2)?).to_string(),
                subject: (*parts.get(3)?).to_string(),
            })
        })
        .collect()
}

pub fn parse_commits(output: &str) -> Vec<GitCommitItem> {
    output
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.splitn(6, '\x1f').collect();
            Some(GitCommitItem {
                hash: (*parts.first()?).to_string(),
                short_hash: (*parts.get(1)?).to_string(),
                author: (*parts.get(2)?).to_string(),
                relative_date: (*parts.get(3)?).to_string(),
                refs: (*parts.get(4)?).to_string(),
                subject: (*parts.get(5)?).to_string(),
            })
        })
        .collect()
}

pub fn validate_rel_path(path: &str) -> Result<(), AppError> {
    if path.is_empty() || path.contains('\0') {
        return Err(AppError::Validation("invalid file path".to_string()));
    }
    Ok(())
}

pub fn validate_commit_hash(hash: &str) -> Result<(), AppError> {
    let ok = (4..=40).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit());
    if !ok {
        return Err(AppError::Validation(format!("invalid commit hash: {hash}")));
    }
    Ok(())
}

pub fn validate_branch_name(branch: &str) -> Result<(), AppError> {
    let ok = !branch.is_empty()
        && branch.len() <= 128
        && !branch.starts_with('-')
        && !branch.chars().any(char::is_whitespace);
    if !ok {
        return Err(AppError::Validation(format!(
            "invalid branch name: {branch}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_porcelain_v2_status_and_branches() {
        let sample = "# branch.head main\n# branch.upstream origin/main\n# branch.ab +2 -1\n1 M. N... 100644 100644 100644 aaa bbb src/main.ts\n1 .M N... 100644 100644 100644 aaa bbb PLAN.md\n? docs/new.md\n";
        let (branch, upstream, ahead, behind, staged, unstaged) = parse_porcelain_v2(sample);
        assert_eq!(branch, "main");
        assert_eq!(upstream.as_deref(), Some("origin/main"));
        assert_eq!((ahead, behind), (2, 1));
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].path, "src/main.ts");
        assert_eq!(unstaged.len(), 2);
        assert!(unstaged[1].is_untracked);
    }

    #[test]
    fn validates_commit_hash_and_branch_flags() {
        assert!(validate_commit_hash("48a15fd").is_ok());
        assert!(validate_commit_hash("--exec").is_err());
        assert!(validate_branch_name("feat/git-view").is_ok());
        assert!(validate_branch_name("--orphan").is_err());
    }
}
