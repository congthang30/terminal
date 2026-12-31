use serde::{Deserialize, Serialize};

use crate::context::entry::EntryRef;
use crate::context::error::ContextError;
use crate::context::identity::ThreadId;

pub const MAX_HANDOFF_DEPTH: i32 = 5;
pub const DEFAULT_TASK_LEASE_MS: i64 = 15 * 60 * 1000;
pub const DEFAULT_TASK_OFFER_TTL_MS: i64 = 4 * 60 * 60 * 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Draft,
    Pending,
    Accepted,
    Working,
    Blocked,
    Completed,
    Failed,
    Rejected,
    Cancelled,
    Expired,
    Verified,
    Disputed,
}

impl TaskStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Pending => "pending",
            Self::Accepted => "accepted",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::Rejected => "rejected",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
            Self::Verified => "verified",
            Self::Disputed => "disputed",
        }
    }

    pub fn parse_str(raw: &str) -> Result<Self, ContextError> {
        match raw {
            "draft" => Ok(Self::Draft),
            "pending" => Ok(Self::Pending),
            "accepted" => Ok(Self::Accepted),
            "working" => Ok(Self::Working),
            "blocked" => Ok(Self::Blocked),
            "completed" => Ok(Self::Completed),
            "failed" => Ok(Self::Failed),
            "rejected" => Ok(Self::Rejected),
            "cancelled" => Ok(Self::Cancelled),
            "expired" => Ok(Self::Expired),
            "verified" => Ok(Self::Verified),
            "disputed" => Ok(Self::Disputed),
            _ => Err(ContextError::invalid("unknown task status")),
        }
    }

    pub fn can_transition_to(self, next: Self) -> bool {
        matches!(
            (self, next),
            (Self::Draft, Self::Pending | Self::Cancelled)
                | (
                    Self::Pending,
                    Self::Accepted | Self::Rejected | Self::Expired | Self::Cancelled
                )
                | (
                    Self::Accepted,
                    Self::Working | Self::Blocked | Self::Cancelled
                )
                | (
                    Self::Working,
                    Self::Blocked | Self::Completed | Self::Failed | Self::Cancelled
                )
                | (Self::Blocked, Self::Working | Self::Cancelled)
                | (Self::Completed, Self::Verified | Self::Disputed)
        )
    }

    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            Self::Failed
                | Self::Rejected
                | Self::Cancelled
                | Self::Expired
                | Self::Verified
                | Self::Disputed
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    Normal,
    High,
    Critical,
}

impl TaskPriority {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
            Self::Critical => "critical",
        }
    }

    pub fn parse_str(raw: &str) -> Result<Self, ContextError> {
        match raw {
            "low" => Ok(Self::Low),
            "normal" => Ok(Self::Normal),
            "high" => Ok(Self::High),
            "critical" => Ok(Self::Critical),
            _ => Err(ContextError::invalid("unknown task priority")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentTask {
    pub id: String,
    pub thread_id: ThreadId,
    pub parent_task_id: Option<String>,
    pub lineage_root_id: String,
    pub hop_depth: i32,
    pub dedupe_key: Option<String>,
    pub source_principal: String,
    pub target_principal: String,
    pub target_instance: Option<String>,
    pub description: String,
    pub priority: TaskPriority,
    pub context_refs: Vec<EntryRef>,
    pub artifact_refs: Vec<String>,
    pub expected_output: Option<String>,
    pub acceptance_criteria: Option<String>,
    pub status: TaskStatus,
    pub revision: i64,
    pub active_fencing_token: i64,
    pub lease_expires_ms: Option<i64>,
    pub cancel_requested: bool,
    pub result_entry_id: Option<String>,
    pub review_entry_id: Option<String>,
    pub created_ms: i64,
    pub expires_ms: i64,
}

#[derive(Debug, Clone)]
pub struct CreateTaskInput {
    pub thread_id: ThreadId,
    pub parent_task_id: Option<String>,
    pub dedupe_key: Option<String>,
    pub source_principal: String,
    pub target_principal: String,
    pub target_instance: Option<String>,
    pub description: String,
    pub priority: TaskPriority,
    pub context_refs: Vec<EntryRef>,
    pub artifact_refs: Vec<String>,
    pub expected_output: Option<String>,
    pub acceptance_criteria: Option<String>,
    pub offer_ttl_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskEvent {
    pub id: i64,
    pub task_id: String,
    pub actor_principal: String,
    pub from_status: Option<TaskStatus>,
    pub to_status: TaskStatus,
    pub fencing_token: i64,
    pub note: Option<String>,
    pub created_ms: i64,
    pub workspace_revision: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_12_state_handoff_transition_matrix() {
        assert!(TaskStatus::Draft.can_transition_to(TaskStatus::Pending));
        assert!(TaskStatus::Pending.can_transition_to(TaskStatus::Accepted));
        assert!(TaskStatus::Accepted.can_transition_to(TaskStatus::Working));
        assert!(TaskStatus::Working.can_transition_to(TaskStatus::Completed));
        assert!(TaskStatus::Completed.can_transition_to(TaskStatus::Verified));
        assert!(TaskStatus::Completed.can_transition_to(TaskStatus::Disputed));
        assert!(!TaskStatus::Draft.can_transition_to(TaskStatus::Working));
        assert!(!TaskStatus::Pending.can_transition_to(TaskStatus::Completed));
        assert!(!TaskStatus::Verified.can_transition_to(TaskStatus::Working));
        assert!(!TaskStatus::Cancelled.can_transition_to(TaskStatus::Pending));
    }
}
