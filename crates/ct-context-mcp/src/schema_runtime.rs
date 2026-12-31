use serde_json::{Value, json};

pub fn runtime_tools() -> Vec<Value> {
    vec![
        tool_def(
            "workspace_get_state",
            "Read workspace Shared State Runtime revision, event sequence, and conflict count for the authenticated grant.",
            json!({ "type": "object", "additionalProperties": false, "properties": {} }),
        ),
        tool_def(
            "agent_list",
            "List registered agent instances in the authorized workspace.",
            json!({ "type": "object", "additionalProperties": false, "properties": {} }),
        ),
        tool_def(
            "conversation_get_latest",
            "Read metadata of the latest authorized conversation for the authenticated agent grant.",
            json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "provider": { "type": "string" },
                    "thread_id": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "conversation_get_messages",
            "Read recent authorized conversation messages for the authenticated agent grant.",
            json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "conversation_id": { "type": "string" },
                    "provider": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 100 }
                }
            }),
        ),
        tool_def(
            "conversation_search",
            "Search authorized conversation messages via Vietnamese-normalized FTS5.",
            json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "exact_phrase": { "type": "boolean" },
                    "provider": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 }
                }
            }),
        ),
        tool_def(
            "context_get",
            "Resolve and compile a budgeted context package for the authenticated agent grant.",
            json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["prompt"],
                "properties": {
                    "prompt": { "type": "string" },
                    "budget": { "type": "string" },
                    "thread_id": { "type": "string" }
                }
            }),
        ),
        tool_def(
            "context_get_delta",
            "Fetch incremental authorized runtime events after a given sequence number.",
            json!({
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "after_sequence": { "type": "integer", "minimum": 0 },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                }
            }),
        ),
        tool_def(
            "context_acknowledge",
            "Record structured context acknowledgement for the authenticated agent grant.",
            json!({
                "type": "object",
                "additionalProperties": false,
                "required": ["delivery_id", "context_revision"],
                "properties": {
                    "delivery_id": { "type": "string" },
                    "context_revision": { "type": "integer", "minimum": 0 },
                    "understood_objective": { "type": "string" },
                    "requirement_ids": { "type": "array", "items": { "type": "string" } },
                    "constraints": { "type": "array", "items": { "type": "string" } },
                    "intended_files": { "type": "array", "items": { "type": "string" } },
                    "missing_context": { "type": "array", "items": { "type": "string" } }
                }
            }),
        ),
        tool_def(
            "evidence_get",
            "List recorded test verification evidence for the authorized thread.",
            json!({ "type": "object", "additionalProperties": false, "properties": {} }),
        ),
    ]
}

fn tool_def(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
    })
}
