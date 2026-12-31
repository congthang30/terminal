use serde::{Deserialize, Serialize};

use crate::context::error::ContextError;
use crate::context::identity::ThreadId;
use crate::context::safety::validate_safe_rel_path;

pub const ADVISORY_CLAIM_DISCLAIMER: &str =
    "Advisory file claim only — does not enforce an OS-level lock.";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileClaim {
    pub id: String,
    pub thread_id: ThreadId,
    pub worktree_key: String,
    pub path_key: String,
    pub display_path: String,
    pub owner_principal: String,
    pub task_id: Option<String>,
    pub fencing_epoch: i64,
    pub expires_ms: i64,
    pub revoked_ms: Option<i64>,
    pub advisory_note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimConflictWarning {
    pub requested_path: String,
    pub conflicting_claim_id: String,
    pub conflicting_owner: String,
    pub worktree_key: String,
    pub advisory_note: String,
}

pub fn normalize_claim_path_key(rel_path: &str) -> Result<(String, String), ContextError> {
    let clean = validate_safe_rel_path(rel_path)?;
    let forward = clean.replace('\\', "/");
    let key = forward.to_ascii_lowercase();
    Ok((key, forward))
}
