use std::path::PathBuf;
use std::sync::Arc;

use ct_core::config_types::{SavedContextState, SavedPaneThreadPin};
use ct_core::context::{
    AgentTask, AutoPublishProviderPolicy, ContextClock, EntryKind, EntryMeta, EntryVersionSummary,
    FileClaim, GrantBinding, LiveConnectionRecord, PendingPairSummary, ReadOutput,
    SharedContextHost, ThreadId, ThreadRecord, WorkspaceId, WorkspaceRegistry,
};
use ct_core::views::agents_monitor::AgentPaneSnapshot;
use gpui::{Context, Entity, Window, prelude::*};

use crate::theme::ThemeTokens;
use crate::views::context_render::render_context_panel;
use crate::views::text_field::InlineTextField;

pub type PullSelectionCallback = Arc<dyn Fn(&gpui::App) -> Option<String> + Send + Sync>;
pub type ContextStateDirtyCallback =
    Arc<dyn Fn(String, String, SavedContextState, &mut gpui::App) + Send + Sync>;
pub type PaneBadgeCallback = Arc<dyn Fn(String, Option<String>, &mut gpui::App) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextSubPanel {
    Timeline,
    ManualShare,
    Access,
    Inbox,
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
    pub(crate) context_host: Arc<SharedContextHost>,
    pub(crate) workspace_id: Option<WorkspaceId>,
    pub(crate) db_path: Option<PathBuf>,
    pub(crate) current_revision: i64,
    pub(crate) workspace_epoch: u64,
    pub(crate) refresh_seq: u64,
    pub(crate) preview_seq: u64,
    pub(crate) is_loading: bool,
    pub(crate) is_sync_in_flight: bool,
    pub(crate) pairing_window_open: bool,
    pub(crate) pair_provider_override: Option<String>,
    pub(crate) applied_search_query: String,
    pub(crate) sub_panel: ContextSubPanel,
    pub(crate) threads: Vec<ThreadRecord>,
    pub(crate) show_archived: bool,
    pub(crate) selected_thread_id: Option<ThreadId>,
    pub(crate) default_thread_id: Option<ThreadId>,
    pub(crate) pane_pins: Vec<SavedPaneThreadPin>,
    pub(crate) entries: Vec<EntryMeta>,
    pub(crate) next_cursor: Option<String>,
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
    pub(crate) active_panes: Vec<AgentPaneSnapshot>,
    pub(crate) share_kind: EntryKind,
    pub(crate) status_notice: Option<String>,
    pub(crate) error_notice: Option<String>,
    pub(crate) new_thread_input: Entity<InlineTextField>,
    pub(crate) search_input: Entity<InlineTextField>,
    pub(crate) share_title_input: Entity<InlineTextField>,
    pub(crate) share_body_input: Entity<InlineTextField>,
    pub(crate) inbox_target_input: Entity<InlineTextField>,
    pub(crate) inbox_desc_input: Entity<InlineTextField>,
    pub(crate) claim_path_input: Entity<InlineTextField>,
    pub(crate) theme: ThemeTokens,
    pub(crate) on_pull_selection: PullSelectionCallback,
    pub(crate) on_state_changed: ContextStateDirtyCallback,
    pub(crate) on_pane_badge: PaneBadgeCallback,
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
        context_host: Arc<SharedContextHost>,
        theme: ThemeTokens,
        on_pull_selection: PullSelectionCallback,
        on_state_changed: ContextStateDirtyCallback,
        on_pane_badge: PaneBadgeCallback,
        cx: &mut Context<Self>,
    ) -> Self {
        let make_field = |id: &str, ph: &str, cx: &mut Context<Self>| {
            let t = theme.clone();
            let (id_s, ph_s) = (id.to_string(), ph.to_string());
            cx.new(|cx| InlineTextField::new(id_s, ph_s, t, None, None, cx))
        };
        let is_enabled = saved.as_ref().is_some_and(|s| s.is_enabled);
        let default_thread_id = saved
            .as_ref()
            .and_then(|s| s.default_thread_id.as_deref())
            .and_then(|raw| ThreadId::parse(raw).ok());
        let pane_pins = saved
            .as_ref()
            .map(|s| s.pane_pins.clone())
            .unwrap_or_default();

        let mut view = Self {
            workspace_name,
            workspace_root,
            is_enabled,
            toggle_phase: if is_enabled {
                ContextTogglePhase::Enabling
            } else {
                ContextTogglePhase::Disabled
            },
            context_host,
            workspace_id: None,
            db_path: None,
            current_revision: 0,
            workspace_epoch: 1,
            refresh_seq: 0,
            preview_seq: 0,
            is_loading: false,
            is_sync_in_flight: false,
            pairing_window_open: false,
            pair_provider_override: None,
            applied_search_query: String::new(),
            sub_panel: ContextSubPanel::Timeline,
            threads: Vec::new(),
            show_archived: false,
            selected_thread_id: default_thread_id.clone(),
            default_thread_id,
            pane_pins,
            entries: Vec::new(),
            next_cursor: None,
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
            active_panes: Vec::new(),
            share_kind: EntryKind::Requirement,
            status_notice: None,
            error_notice: None,
            new_thread_input: make_field("ctx-new-thread", "New thread title...", cx),
            search_input: make_field("ctx-search", "Search Vietnamese, identifiers...", cx),
            share_title_input: make_field("ctx-share-title", "Entry title (optional)...", cx),
            share_body_input: make_field("ctx-share-body", "Content to share...", cx),
            inbox_target_input: make_field("ctx-inbox-target", "Target (e.g. agy-01)...", cx),
            inbox_desc_input: make_field("ctx-inbox-desc", "Handoff task description...", cx),
            claim_path_input: make_field(
                "ctx-claim-path",
                "Advisory path (e.g. src/app.rs)...",
                cx,
            ),
            theme,
            on_pull_selection,
            on_state_changed,
            on_pane_badge,
        };
        if view.is_enabled {
            view.enable_and_load_workspace_async(cx);
        }
        view
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        for field in [
            &self.new_thread_input,
            &self.search_input,
            &self.share_title_input,
            &self.share_body_input,
            &self.inbox_target_input,
            &self.inbox_desc_input,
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
        self.clear_all_workspace_drafts_and_state(cx);
        self.workspace_name = workspace_name;
        self.workspace_root = workspace_root;
        let want_enabled = saved.as_ref().is_some_and(|s| s.is_enabled);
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
        }
        cx.notify();
    }

    pub fn saved_state(&self) -> SavedContextState {
        SavedContextState {
            is_enabled: self.is_enabled,
            default_thread_id: self
                .default_thread_id
                .as_ref()
                .map(|t| t.as_str().to_string()),
            pane_pins: self.pane_pins.clone(),
        }
    }

    pub(crate) fn notify_saved_state(&self, cx: &mut gpui::App) {
        let cb = Arc::clone(&self.on_state_changed);
        let (n, r, s) = (
            self.workspace_name.clone(),
            self.workspace_root.clone(),
            self.saved_state(),
        );
        cb(n, r, s, cx);
    }

    pub(crate) fn selected_thread_title(&self) -> Option<String> {
        let tid = self.selected_thread_id.as_ref()?;
        self.threads
            .iter()
            .find(|t| &t.id == tid)
            .map(|t| t.title.clone())
    }

    pub(crate) fn resolve_workspace_db(
        name: &str,
        root: &str,
    ) -> Result<(WorkspaceId, PathBuf), String> {
        let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
        let ws = reg
            .register_or_resolve(name, root, ContextClock::System.now_ms())
            .map_err(|e| e.to_string())?;
        Ok((ws.id.clone(), reg.db_path_for(&ws.id)))
    }
}

impl Render for ContextPanelView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render_context_panel(self, cx)
    }
}
