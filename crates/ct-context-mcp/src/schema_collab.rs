use serde_json::{Value, json};

pub const DESC_TASK_LIST: &str = "List authorized agent handoff tasks in the active thread. Returns task ids, statuses, revisions, fencing tokens, pinned context refs, and target principals. Does not start or execute any task.";

pub const DESC_TASK_UPDATE: &str = "Update a handoff task assigned to this agent (accept, start, block, resume, complete, reject) using optimistic revision or fencing_token. Never executes commands; human verification stays exclusive to CT-Terminal UI.";

pub const DESC_CLAIM: &str = "Manage advisory file claims (acquire, release, list) in the active thread's worktree to warn other agents about concurrent edits. Advisory only — not an OS file lock.";

pub fn collab_tools() -> Vec<Value> {
    vec![
        json!({
            "name": "context_task_list",
            "description": DESC_TASK_LIST,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "only_mine": {"type": "boolean"}
                }
            },
            "outputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "tasks": {"type": "array"}
                },
                "required": ["tasks"]
            }
        }),
        json!({
            "name": "context_task_update",
            "description": DESC_TASK_UPDATE,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "action": {"enum": ["accept", "start", "block", "resume", "complete", "reject"]},
                    "task_id": {"type": "string", "minLength": 1, "maxLength": 80},
                    "expected_revision": {"type": "integer", "minimum": 1},
                    "fencing_token": {"type": "integer", "minimum": 1},
                    "result_entry_id": {"type": "string", "minLength": 1, "maxLength": 80},
                    "reason": {"type": "string", "minLength": 1, "maxLength": 256},
                    "lease_ms": {"type": "integer", "minimum": 1000, "maximum": 3600000}
                },
                "required": ["action", "task_id"]
            },
            "outputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "task": {"type": "object"}
                },
                "required": ["task"]
            }
        }),
        json!({
            "name": "context_claim",
            "description": DESC_CLAIM,
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "action": {"enum": ["acquire", "release", "list"]},
                    "worktree_key": {"type": "string", "minLength": 1, "maxLength": 256},
                    "rel_path": {"type": "string", "minLength": 1, "maxLength": 256},
                    "claim_id": {"type": "string", "minLength": 1, "maxLength": 80},
                    "task_id": {"type": "string", "minLength": 1, "maxLength": 80},
                    "ttl_ms": {"type": "integer", "minimum": 5000, "maximum": 3600000}
                },
                "required": ["action"]
            },
            "outputSchema": {
                "type": "object",
                "properties": {
                    "advisory_only": {"type": "boolean"}
                },
                "required": ["advisory_only"]
            }
        }),
    ]
}
