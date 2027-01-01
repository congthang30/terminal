use ct_core::context::{AgentInstanceId, ConversationId};
use ct_core::shared_runtime::{
    AgentInstanceRecord, AuthorizedConversationSummary, CapturedConversationMessage,
    CompiledContextPackage, NativeSyncReport, NativeSyncStatus, RuntimeHealthReport,
    TokenBudgetPreset, WorkspaceConflictReport,
};

#[derive(Debug, Clone)]
pub struct RuntimePanelState {
    pub health: Option<RuntimeHealthReport>,
    pub agents: Vec<AgentInstanceRecord>,
    pub selected_inspect_agent_id: Option<AgentInstanceId>,
    pub conversations: Vec<AuthorizedConversationSummary>,
    pub selected_conversation_id: Option<ConversationId>,
    pub pending_delete_conv_id: Option<ConversationId>,
    pub selected_messages: Vec<CapturedConversationMessage>,
    pub conflicts: Vec<WorkspaceConflictReport>,
    pub compiled_preview: Option<CompiledContextPackage>,
    pub budget_preset: TokenBudgetPreset,
    pub last_sync_status: Option<NativeSyncStatus>,
    pub last_sync_ms: Option<i64>,
    pub last_sync_error: Option<String>,
    pub last_synced_count: usize,
    pub runtime_refresh_seq: u64,
    pub conversation_seq: u64,
    pub inspector_seq: u64,
    pub mcp_enabled: bool,
    pub is_mcp_toggling: bool,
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
            pending_delete_conv_id: None,
            selected_messages: Vec::new(),
            conflicts: Vec::new(),
            compiled_preview: None,
            budget_preset: TokenBudgetPreset::Standard,
            last_sync_status: None,
            last_sync_ms: None,
            last_sync_error: None,
            last_synced_count: 0,
            runtime_refresh_seq: 0,
            conversation_seq: 0,
            inspector_seq: 0,
            mcp_enabled: false,
            is_mcp_toggling: false,
            is_loading: false,
        }
    }
}

impl RuntimePanelState {
    pub fn select_agent(&mut self, agent_id: AgentInstanceId) {
        self.selected_inspect_agent_id = Some(agent_id);
        self.invalidate_async_views();
    }

    pub fn invalidate_async_views(&mut self) {
        self.runtime_refresh_seq = self.runtime_refresh_seq.wrapping_add(1);
        self.conversation_seq = self.conversation_seq.wrapping_add(1);
        self.inspector_seq = self.inspector_seq.wrapping_add(1);
        self.conversations.clear();
        self.selected_conversation_id = None;
        self.pending_delete_conv_id = None;
        self.selected_messages.clear();
        self.compiled_preview = None;
    }

    pub fn next_refresh_seq(&mut self) -> u64 {
        self.runtime_refresh_seq = self.runtime_refresh_seq.wrapping_add(1);
        self.runtime_refresh_seq
    }
    pub fn next_conversation_seq(&mut self) -> u64 {
        self.conversation_seq = self.conversation_seq.wrapping_add(1);
        self.conversation_seq
    }
    pub fn next_inspector_seq(&mut self) -> u64 {
        self.inspector_seq = self.inspector_seq.wrapping_add(1);
        self.inspector_seq
    }
    pub fn should_apply_refresh(&self, seq: u64) -> bool {
        self.runtime_refresh_seq == seq
    }
    pub fn should_apply_conversation(&self, seq: u64, conv_id: &ConversationId) -> bool {
        self.conversation_seq == seq && self.selected_conversation_id.as_ref() == Some(conv_id)
    }
    pub fn should_apply_inspector(&self, seq: u64) -> bool {
        self.inspector_seq == seq
    }

    pub fn apply_sync_report(
        &mut self,
        sync_res: Result<NativeSyncReport, String>,
        now_ms: i64,
    ) -> (usize, bool) {
        let prev = (
            self.last_sync_status,
            self.last_sync_error.clone(),
            self.last_sync_ms,
            self.last_synced_count,
        );
        let inserted = match sync_res {
            Ok(rep) => {
                let st = rep.status();
                self.last_sync_status = Some(st);
                match st {
                    NativeSyncStatus::Synced | NativeSyncStatus::Idle => {
                        self.last_sync_ms = Some(now_ms);
                        self.last_sync_error = None;
                    }
                    NativeSyncStatus::Unavailable => self.last_sync_error = None,
                    NativeSyncStatus::Failed => {
                        self.last_sync_error = rep.last_error.or_else(|| {
                            Some(format!("{} session(s) failed sync", rep.failed_sessions))
                        });
                    }
                }
                self.last_synced_count = rep.inserted_messages;
                rep.inserted_messages
            }
            Err(err_msg) => {
                self.last_sync_status = Some(NativeSyncStatus::Failed);
                self.last_sync_error = Some(err_msg);
                0
            }
        };
        let ui_changed = prev.0 != self.last_sync_status
            || prev.1 != self.last_sync_error
            || prev.2 != self.last_sync_ms
            || prev.3 != self.last_synced_count;
        (inserted, ui_changed)
    }

    pub fn format_sync_status_line(&self) -> String {
        match self.last_sync_status {
            Some(NativeSyncStatus::Failed) => {
                let err = self.last_sync_error.as_deref().unwrap_or("unknown error");
                match self.last_sync_ms {
                    Some(ms) => format!("Sync failed: {err} (last ok ts={ms})"),
                    None => format!("Sync failed: {err}"),
                }
            }
            Some(NativeSyncStatus::Unavailable) => {
                "Unavailable: no supported provider session found for this workspace.".into()
            }
            Some(NativeSyncStatus::Synced) => format!(
                "Synced: ts={} ({} new messages)",
                self.last_sync_ms.unwrap_or(0),
                self.last_synced_count
            ),
            Some(NativeSyncStatus::Idle) => format!(
                "Up to date: ts={} (0 new messages)",
                self.last_sync_ms.unwrap_or(0)
            ),
            None => "Waiting for first native session sync tick...".into(),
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
        "DB v{} ({integrity}) · rev {} · ev#{} · {} agents · {} convs · {} FTS msgs · MCP {mcp} · {} event-store failed",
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
        assert!(
            line.contains("DB v9 (OK)") && line.contains("MCP OFF") && line.contains("25 FTS msgs")
        );
        assert_eq!(format_storage_kb(2048), "2 KiB");
    }

    #[test]
    fn switching_agent_invalidates_inflight_async_seqs_and_clears_selection() {
        let mut st = RuntimePanelState::default();
        let ag1 = AgentInstanceId::parse("ag_one").unwrap_or_else(|_| unreachable!());
        let ag2 = AgentInstanceId::parse("ag_two").unwrap_or_else(|_| unreachable!());
        let conv = ConversationId::parse("conv_one").unwrap_or_else(|_| unreachable!());

        st.select_agent(ag1.clone());
        let r1 = st.next_refresh_seq();
        let c1 = st.next_conversation_seq();
        let i1 = st.next_inspector_seq();
        st.selected_conversation_id = Some(conv.clone());
        assert!(st.should_apply_refresh(r1));
        assert!(st.should_apply_conversation(c1, &conv));
        assert!(st.should_apply_inspector(i1));

        st.select_agent(ag2.clone());
        assert_eq!(st.selected_inspect_agent_id.as_ref(), Some(&ag2));
        assert!(st.conversations.is_empty() && st.selected_conversation_id.is_none());
        assert!(st.selected_messages.is_empty() && st.compiled_preview.is_none());
        assert!(!st.should_apply_refresh(r1) && !st.should_apply_conversation(c1, &conv));
        assert!(!st.should_apply_inspector(i1));
    }

    #[test]
    fn formats_all_four_native_sync_statuses_and_transitions_accurately() {
        let mut st = RuntimePanelState::default();
        assert!(st.format_sync_status_line().contains("Waiting"));

        let idle = NativeSyncReport {
            available_providers: 1,
            ..Default::default()
        };
        assert_eq!(st.apply_sync_report(Ok(idle.clone()), 1000), (0, true));
        assert!(st.format_sync_status_line().contains("Up to date: ts=1000"));

        let fail = NativeSyncReport {
            available_providers: 1,
            failed_sessions: 1,
            last_error: Some("db corrupt".into()),
            ..Default::default()
        };
        assert_eq!(st.apply_sync_report(Ok(fail.clone()), 2000), (0, true));
        assert_eq!(st.last_sync_ms, Some(1000));
        let failed = st.format_sync_status_line();
        assert!(failed.contains("Sync failed: db corrupt") && failed.contains("last ok ts=1000"));
        assert_eq!(st.apply_sync_report(Ok(fail), 3000), (0, false));

        assert_eq!(
            st.apply_sync_report(Ok(NativeSyncReport::default()), 4000),
            (0, true)
        );
        assert!(st.format_sync_status_line().contains("Unavailable"));
        assert_eq!(st.last_sync_ms, Some(1000));

        assert_eq!(st.apply_sync_report(Ok(idle), 5000), (0, true));
        let synced = NativeSyncReport {
            available_providers: 1,
            inserted_messages: 3,
            ..Default::default()
        };
        assert_eq!(st.apply_sync_report(Ok(synced), 6000), (3, true));
        assert!(
            st.format_sync_status_line()
                .contains("Synced: ts=6000 (3 new messages)")
        );
    }
}
