use ct_core::context::{AgentInstanceId, ConversationId};
use ct_core::shared_runtime::{
    AgentInstanceRecord, AuthorizedConversationSummary, CapturedConversationMessage,
    CompiledContextPackage, RuntimeHealthReport, TokenBudgetPreset, WorkspaceConflictReport,
};

#[derive(Debug, Clone)]
pub struct RuntimePanelState {
    pub health: Option<RuntimeHealthReport>,
    pub agents: Vec<AgentInstanceRecord>,
    pub selected_inspect_agent_id: Option<AgentInstanceId>,
    pub conversations: Vec<AuthorizedConversationSummary>,
    pub selected_conversation_id: Option<ConversationId>,
    pub selected_messages: Vec<CapturedConversationMessage>,
    pub conflicts: Vec<WorkspaceConflictReport>,
    pub compiled_preview: Option<CompiledContextPackage>,
    pub budget_preset: TokenBudgetPreset,
    pub last_sync_ms: Option<i64>,
    pub last_sync_error: Option<String>,
    pub last_synced_count: usize,
    pub conversation_seq: u64,
    pub mcp_enabled: bool,
    pub is_loading: bool,
}

impl Default for RuntimePanelState {
    fn default() -> Self {
        Self {
            health: None,
            agents: Vec::new(),
            selected_inspect_agent_id: None,
            conversations: Vec::new(),
            selected_conversation_id: None,
            selected_messages: Vec::new(),
            conflicts: Vec::new(),
            compiled_preview: None,
            budget_preset: TokenBudgetPreset::Standard,
            last_sync_ms: None,
            last_sync_error: None,
            last_synced_count: 0,
            conversation_seq: 0,
            mcp_enabled: false,
            is_loading: false,
        }
    }
}

pub fn parse_saved_budget(
    saved: Option<&ct_core::config_types::SavedContextState>,
) -> TokenBudgetPreset {
    saved
        .and_then(|s| s.delivery_budget.as_deref())
        .map_or(TokenBudgetPreset::Standard, TokenBudgetPreset::parse_label)
}

pub fn format_health_summary(h: &RuntimeHealthReport) -> String {
    let integrity = if h.is_sqlite_integrity_ok {
        "OK"
    } else {
        "ERR"
    };
    let mcp = if h.mcp_enabled { "ON" } else { "OFF" };
    format!(
        "DB v{} ({integrity}) · rev {} · ev#{} · {} agents · {} convs · {} FTS msgs · MCP {mcp} · {} failed",
        h.schema_version,
        h.workspace_revision,
        h.latest_event_sequence,
        h.registered_agents,
        h.conversation_count,
        h.indexed_message_count,
        h.unresolved_failed_events,
    )
}

pub fn format_storage_kb(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MiB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KiB", bytes.div_ceil(1024))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_core::context::WorkspaceId;

    #[test]
    fn formats_runtime_health_and_storage_cleanly() {
        let report = RuntimeHealthReport {
            workspace_id: WorkspaceId::parse("ws_ui_test").unwrap_or_else(|_| unreachable!()),
            workspace_enabled: true,
            workspace_revision: 12,
            schema_version: 9,
            mcp_enabled: false,
            ipc_running: false,
            active_workers: 1,
            registered_agents: 3,
            active_sessions: 2,
            conversation_count: 4,
            indexed_message_count: 25,
            latest_event_sequence: 40,
            unresolved_failed_events: 0,
            storage_bytes: 2048,
            is_sqlite_integrity_ok: true,
        };
        let line = format_health_summary(&report);
        assert!(line.contains("DB v9 (OK)"));
        assert!(line.contains("MCP OFF"));
        assert!(line.contains("25 FTS msgs"));
        assert_eq!(format_storage_kb(2048), "2 KiB");
    }
}
