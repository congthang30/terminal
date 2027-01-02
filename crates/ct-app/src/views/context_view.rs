use std::path::PathBuf;
use std::sync::Arc;

use ct_core::config_types::{SavedContextState, SavedPaneThreadPin};
use ct_core::context::{
    AgentTask, AutoPublishProviderPolicy, EntryKind, EntryMeta, EntryVersionSummary, FileClaim,
    GrantBinding, LiveConnectionRecord, PendingPairSummary, ReadOutput, StoreEpoch, ThreadId,
    ThreadRecord, WorkspaceId,
};
use ct_core::shared_runtime::SharedStateRuntime;
use ct_core::views::agents_monitor::AgentPaneSnapshot;
use gpui::{Context, Entity, Window, prelude::*};

use crate::theme::ThemeTokens;
use crate::views::context_render::render_context_panel;
use crate::views::context_runtime_state::{RuntimePanelState, parse_saved_budget};
use crate::views::context_sessions_state::{AutoCleanDaysCallback, ContextSessionsState};
use crate::views::text_field::InlineTextField;

pub type PullSelectionCallback = Arc<dyn Fn(&gpui::App) -> Option<String> + Send + Sync>;
pub type ContextStateDirtyCallback =
    Arc<dyn Fn(String, String, SavedContextState, &mut gpui::App) + Send + Sync>;
pub type PaneBadgeCallback =
    Arc<dyn Fn(String, String, String, Option<String>, &mut gpui::App) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextSubPanel {
    Conversations,
    Inspector,
    SyncHealth,
    Advanced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdvancedSubPanel {
    McpAdapter,
    Documents,
    ManualShare,
    Handoff,
    ExportProjections,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextTogglePhase {
    Disabled,
    Enabling,
    Enabled,
    Disabling,
    Failed,
}

pub struct ContextPanelView {
    pub(crate) workspace_name: String,
    pub(crate) workspace_root: String,
    pub(crate) is_enabled: bool,
    pub(crate) toggle_phase: ContextTogglePhase,
    pub(crate) shared_runtime: Arc<SharedStateRuntime>,
    pub(crate) workspace_id: Option<WorkspaceId>,
    pub(crate) db_path: Option<PathBuf>,
    pub(crate) current_store_epoch: Option<StoreEpoch>,
    pub(crate) current_revision: i64,
    pub(crate) workspace_epoch: u64,
    pub(crate) thread_epoch: u64,
    pub(crate) refresh_seq: u64,
    pub(crate) preview_seq: u64,
    pub(crate) is_loading: bool,
    pub(crate) is_sync_in_flight: bool,
    pub(crate) pairing_window_open: bool,
    pub(crate) pair_provider_override: Option<String>,
    pub(crate) applied_search_query: String,
    pub(crate) sub_panel: ContextSubPanel,
    pub(crate) advanced_tab: AdvancedSubPanel,
    pub(crate) threads: Vec<ThreadRecord>,
    pub(crate) show_archived: bool,
    pub(crate) selected_thread_id: Option<ThreadId>,
    pub(crate) default_thread_id: Option<ThreadId>,
    pub(crate) pane_pins: Vec<SavedPaneThreadPin>,
    pub(crate) entries: Vec<EntryMeta>,
    pub(crate) next_cursor: Option<String>,
    pub(crate) show_agent_choices: bool,
    pub(crate) show_filters: bool,
    pub(crate) kind_filter: Option<EntryKind>,
    pub(crate) provider_filter: Option<String>,
    pub(crate) selected_entry: Option<ReadOutput>,
    pub(crate) thread_summary_text: Option<String>,
    pub(crate) series_history: Vec<EntryVersionSummary>,
    pub(crate) pending_delete_id: Option<String>,
    pub(crate) grants: Vec<GrantBinding>,
    pub(crate) pending_pairs: Vec<PendingPairSummary>,
    pub(crate) live_connections: Vec<LiveConnectionRecord>,
    pub(crate) claims: Vec<FileClaim>,
    pub(crate) auto_publish_policies: Vec<AutoPublishProviderPolicy>,
    pub(crate) tasks: Vec<AgentTask>,
    pub(crate) selected_handoff_target: Option<String>,
    pub(crate) active_panes: Vec<AgentPaneSnapshot>,
    pub(crate) share_kind: EntryKind,
    pub(crate) status_notice: Option<String>,
    pub(crate) error_notice: Option<String>,
    pub(crate) runtime_state: RuntimePanelState,
    pub(crate) sessions_state: ContextSessionsState,
    pub(crate) new_session_input: Entity<InlineTextField>,
    pub(crate) new_thread_input: Entity<InlineTextField>,
    pub(crate) search_input: Entity<InlineTextField>,
    pub(crate) share_title_input: Entity<InlineTextField>,
    pub(crate) share_body_input: Entity<InlineTextField>,
    pub(crate) inbox_desc_input: Entity<InlineTextField>,
    pub(crate) inbox_expected_output_input: Entity<InlineTextField>,
    pub(crate) claim_path_input: Entity<InlineTextField>,
    pub(crate) theme: ThemeTokens,
    pub(crate) on_pull_selection: PullSelectionCallback,
    pub(crate) on_state_changed: ContextStateDirtyCallback,
    pub(crate) on_pane_badge: PaneBadgeCallback,
    pub(crate) on_auto_clean_days_changed: AutoCleanDaysCallback,
}

impl ContextPanelView {
    #[allow(
        clippy::too_many_arguments,
        reason = "wires workspace state, host coordinator, and callbacks from AgentsView"
    )]
    pub fn new(
        workspace_name: String,
        workspace_root: String,
        saved: Option<SavedContextState>,
        auto_clean_days: u32,
        shared_runtime: Arc<SharedStateRuntime>,
        theme: ThemeTokens,
        on_pull_selection: PullSelectionCallback,
        on_state_changed: ContextStateDirtyCallback,
        on_pane_badge: PaneBadgeCallback,
        on_auto_clean_days_changed: AutoCleanDaysCallback,
        cx: &mut Context<Self>,
    ) -> Self {
        let make_field = |id: &str, ph: &str, cx: &mut Context<Self>| {
            let t = theme.clone();
            cx.new(|cx| InlineTextField::new(id.to_string(), ph.to_string(), t, None, None, cx))
        };
        let is_enabled = saved.as_ref().is_some_and(|s| s.is_enabled);
        let mcp_enabled = saved.as_ref().is_some_and(|s| s.mcp_enabled);
        let budget_preset = parse_saved_budget(saved.as_ref());
        let default_thread_id = saved
            .as_ref()
            .and_then(|s| s.default_thread_id.as_deref())
            .and_then(|raw| ThreadId::parse(raw).ok());
        let pane_pins = saved.map(|s| s.pane_pins).unwrap_or_default();
        let toggle_phase = if is_enabled {
            ContextTogglePhase::Enabling
        } else {
            ContextTogglePhase::Disabled
        };

        let mut view = Self {
            workspace_name,
            workspace_root,
            is_enabled,
            toggle_phase,
            shared_runtime,
            workspace_id: None,
            db_path: None,
            current_store_epoch: None,
            current_revision: 0,
            workspace_epoch: 1,
            thread_epoch: 1,
            refresh_seq: 0,
            preview_seq: 0,
            is_loading: false,
            is_sync_in_flight: false,
            pairing_window_open: false,
            pair_provider_override: None,
            applied_search_query: String::new(),
            sub_panel: ContextSubPanel::Conversations,
            advanced_tab: AdvancedSubPanel::McpAdapter,
            threads: Vec::new(),
            show_archived: false,
            selected_thread_id: default_thread_id.clone(),
            default_thread_id,
            pane_pins,
            entries: Vec::new(),
            next_cursor: None,
            show_agent_choices: false,
            show_filters: false,
            kind_filter: None,
            provider_filter: None,
            selected_entry: None,
            thread_summary_text: None,
            series_history: Vec::new(),
            pending_delete_id: None,
            grants: Vec::new(),
            pending_pairs: Vec::new(),
            live_connections: Vec::new(),
            claims: Vec::new(),
            auto_publish_policies: Vec::new(),
            tasks: Vec::new(),
            selected_handoff_target: None,
            active_panes: Vec::new(),
            share_kind: EntryKind::Requirement,
            status_notice: None,
            error_notice: None,
            runtime_state: RuntimePanelState {
                budget_preset,
                mcp_enabled,
                ..RuntimePanelState::default()
            },
            sessions_state: ContextSessionsState::new(auto_clean_days),
            new_session_input: make_field("ctx-new-session", "Context session name...", cx),
            new_thread_input: make_field("ctx-new-thread", "New thread title...", cx),
            search_input: make_field("ctx-search", "Keywords or topic", cx),
            share_title_input: make_field("ctx-share-title", "Entry title (optional)...", cx),
            share_body_input: make_field("ctx-share-body", "Content to share...", cx),
            inbox_desc_input: make_field("ctx-inbox-desc", "Handoff task description...", cx),
            inbox_expected_output_input: make_field("ctx-inbox-output", "Expected output...", cx),
            claim_path_input: make_field("ctx-claim-path", "Advisory path (e.g. src/app.rs)", cx),
            theme,
            on_pull_selection,
            on_state_changed,
            on_pane_badge,
            on_auto_clean_days_changed,
        };
        if view.is_enabled {
            view.enable_and_load_workspace_async(cx);
        } else {
            view.clean_expired_sessions_async(true, cx);
        }
        view
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        for field in [
            &self.new_session_input,
            &self.new_thread_input,
            &self.search_input,
            &self.share_title_input,
            &self.share_body_input,
            &self.inbox_desc_input,
            &self.inbox_expected_output_input,
            &self.claim_path_input,
        ] {
            field.update(cx, |f, cx| f.set_theme(theme.clone(), cx));
        }
        cx.notify();
    }

    pub fn set_active_panes(&mut self, panes: Vec<AgentPaneSnapshot>, cx: &mut Context<Self>) {
        let same = self.active_panes.len() == panes.len()
            && self
                .active_panes
                .iter()
                .zip(panes.iter())
                .all(|(a, b)| a.pane_id == b.pane_id && a.pid == b.pid && a.status == b.status);
        if same {
            return;
        }
        self.active_panes = panes;
        if self.is_enabled {
            cx.notify();
        }
    }

    pub fn sync_workspace(
        &mut self,
        workspace_name: String,
        workspace_root: String,
        saved: Option<SavedContextState>,
        cx: &mut Context<Self>,
    ) {
        self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        self.show_agent_choices = false;
        self.clear_all_workspace_drafts_and_state(cx);
        self.runtime_state = RuntimePanelState::default();
        self.workspace_name = workspace_name;
        self.workspace_root = workspace_root;
        let want_enabled = saved.as_ref().is_some_and(|s| s.is_enabled);
        self.runtime_state.mcp_enabled = saved.as_ref().is_some_and(|s| s.mcp_enabled);
        self.runtime_state.budget_preset = parse_saved_budget(saved.as_ref());
        self.is_enabled = false;
        self.toggle_phase = if want_enabled {
            ContextTogglePhase::Enabling
        } else {
            ContextTogglePhase::Disabled
        };
        self.default_thread_id = saved
            .as_ref()
            .and_then(|s| s.default_thread_id.as_deref())
            .and_then(|raw| ThreadId::parse(raw).ok());
        self.selected_thread_id = self.default_thread_id.clone();
        self.pane_pins = saved.map(|s| s.pane_pins).unwrap_or_default();
        if want_enabled {
            self.enable_and_load_workspace_async(cx);
        } else {
            self.clean_expired_sessions_async(true, cx);
        }
        cx.notify();
    }
}
impl Render for ContextPanelView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render_context_panel(self, cx)
    }
}
