use std::path::{Path, PathBuf};
use std::sync::Arc;

use ct_core::config_types::SavedContextState;
use ct_core::context::{
    Actor, AgentTask, ContextClock, ContextStore, EntryKind, EntryMeta, EntryRef,
    EntryVersionSummary, GrantBinding, ReadOutput, StoreConfig, ThreadId, ThreadRecord,
    WorkspaceId, WorkspaceRegistry,
};
use ct_core::views::agents_monitor::AgentPaneSnapshot;
use gpui::{Context, Entity, Window, prelude::*};

use crate::theme::ThemeTokens;
use crate::views::context_render::render_context_panel;
use crate::views::text_field::InlineTextField;

pub type PullSelectionCallback = Arc<dyn Fn(&gpui::App) -> Option<String> + Send + Sync>;
pub type ContextStateDirtyCallback = Arc<dyn Fn(SavedContextState, &mut gpui::App) + Send + Sync>;
pub type PaneBadgeCallback = Arc<dyn Fn(String, Option<String>, &mut gpui::App) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextSubPanel {
    Timeline,
    ManualShare,
    Access,
    Inbox,
}

pub struct ContextPanelView {
    pub(crate) workspace_name: String,
    pub(crate) workspace_root: String,
    pub(crate) is_enabled: bool,
    pub(crate) workspace_id: Option<WorkspaceId>,
    pub(crate) db_path: Option<PathBuf>,
    pub(crate) current_revision: i64,
    pub(crate) generation: u64,
    pub(crate) is_loading: bool,
    pub(crate) sub_panel: ContextSubPanel,
    pub(crate) threads: Vec<ThreadRecord>,
    pub(crate) show_archived: bool,
    pub(crate) selected_thread_id: Option<ThreadId>,
    pub(crate) default_thread_id: Option<ThreadId>,
    pub(crate) entries: Vec<EntryMeta>,
    pub(crate) kind_filter: Option<EntryKind>,
    pub(crate) provider_filter: Option<String>,
    pub(crate) selected_entry: Option<ReadOutput>,
    pub(crate) thread_summary_text: Option<String>,
    pub(crate) series_history: Vec<EntryVersionSummary>,
    pub(crate) pending_delete_id: Option<String>,
    pub(crate) grants: Vec<GrantBinding>,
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
    pub(crate) theme: ThemeTokens,
    pub(crate) on_pull_selection: PullSelectionCallback,
    pub(crate) on_state_changed: ContextStateDirtyCallback,
    pub(crate) on_pane_badge: PaneBadgeCallback,
}

impl ContextPanelView {
    #[allow(
        clippy::too_many_arguments,
        reason = "wires workspace state and callbacks from AgentsView"
    )]
    pub fn new(
        workspace_name: String,
        workspace_root: String,
        saved: Option<SavedContextState>,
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
        let new_thread_input = make_field("ctx-new-thread", "New thread title...", cx);
        let search_input = make_field("ctx-search", "Search title, summary, tags...", cx);
        let share_title_input = make_field("ctx-share-title", "Entry title (optional)...", cx);
        let share_body_input = make_field(
            "ctx-share-body",
            "Content to share (or Pull Selection)...",
            cx,
        );
        let inbox_target_input = make_field("ctx-inbox-target", "Target (e.g. agy-01)...", cx);
        let inbox_desc_input = make_field("ctx-inbox-desc", "Handoff task description...", cx);
        let is_enabled = saved.as_ref().is_some_and(|s| s.is_enabled);
        let default_thread_id = saved
            .as_ref()
            .and_then(|s| s.default_thread_id.as_deref())
            .and_then(|raw| ThreadId::parse(raw).ok());

        let mut view = Self {
            workspace_name,
            workspace_root,
            is_enabled,
            workspace_id: None,
            db_path: None,
            current_revision: 0,
            generation: 1,
            is_loading: false,
            sub_panel: ContextSubPanel::Timeline,
            threads: Vec::new(),
            show_archived: false,
            selected_thread_id: default_thread_id.clone(),
            default_thread_id,
            entries: Vec::new(),
            kind_filter: None,
            provider_filter: None,
            selected_entry: None,
            thread_summary_text: None,
            series_history: Vec::new(),
            pending_delete_id: None,
            grants: Vec::new(),
            tasks: Vec::new(),
            active_panes: Vec::new(),
            share_kind: EntryKind::Requirement,
            status_notice: None,
            error_notice: None,
            new_thread_input,
            search_input,
            share_title_input,
            share_body_input,
            inbox_target_input,
            inbox_desc_input,
            theme,
            on_pull_selection,
            on_state_changed,
            on_pane_badge,
        };
        if view.is_enabled {
            view.refresh_workspace_async(cx);
        }
        view
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        self.new_thread_input
            .update(cx, |f, cx| f.set_theme(theme.clone(), cx));
        self.search_input
            .update(cx, |f, cx| f.set_theme(theme.clone(), cx));
        self.share_title_input
            .update(cx, |f, cx| f.set_theme(theme.clone(), cx));
        self.share_body_input
            .update(cx, |f, cx| f.set_theme(theme.clone(), cx));
        self.inbox_target_input
            .update(cx, |f, cx| f.set_theme(theme.clone(), cx));
        self.inbox_desc_input
            .update(cx, |f, cx| f.set_theme(theme, cx));
        cx.notify();
    }

    pub fn set_active_panes(&mut self, panes: Vec<AgentPaneSnapshot>, cx: &mut Context<Self>) {
        self.active_panes = panes;
        cx.notify();
    }

    pub fn sync_workspace(
        &mut self,
        workspace_name: String,
        workspace_root: String,
        saved: Option<SavedContextState>,
        cx: &mut Context<Self>,
    ) {
        self.generation = self.generation.wrapping_add(1);
        self.workspace_name = workspace_name;
        self.workspace_root = workspace_root;
        self.is_enabled = saved.as_ref().is_some_and(|s| s.is_enabled);
        self.default_thread_id = saved
            .as_ref()
            .and_then(|s| s.default_thread_id.as_deref())
            .and_then(|raw| ThreadId::parse(raw).ok());
        self.selected_thread_id = self.default_thread_id.clone();
        self.workspace_id = None;
        self.db_path = None;
        self.threads.clear();
        self.entries.clear();
        self.selected_entry = None;
        self.thread_summary_text = None;
        self.series_history.clear();
        self.grants.clear();
        self.tasks.clear();
        self.error_notice = None;
        self.status_notice = None;
        if self.is_enabled {
            self.refresh_workspace_async(cx);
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
            pane_pins: Vec::new(),
        }
    }

    pub(crate) fn notify_saved_state(&self, cx: &mut gpui::App) {
        let cb = Arc::clone(&self.on_state_changed);
        cb(self.saved_state(), cx);
    }

    pub(crate) fn selected_thread_title(&self) -> Option<String> {
        let tid = self.selected_thread_id.as_ref()?;
        self.threads
            .iter()
            .find(|t| &t.id == tid)
            .map(|t| t.title.clone())
    }

    pub(crate) fn open_store_for_workspace(
        name: &str,
        root: &str,
    ) -> Result<(WorkspaceId, PathBuf, ContextStore), String> {
        let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
        let now_ms = ContextClock::System.now_ms();
        let ws = reg
            .register_or_resolve(name, root, now_ms)
            .map_err(|e| e.to_string())?;
        let db_path = reg.db_path_for(&ws.id);
        let store = ContextStore::open(&db_path, StoreConfig::for_app(ws.id.clone()))
            .map_err(|e| e.to_string())?;
        Ok((ws.id, db_path, store))
    }

    pub(crate) fn open_existing_store(
        ws_id: &WorkspaceId,
        db_path: &Path,
    ) -> Result<ContextStore, String> {
        ContextStore::open(db_path, StoreConfig::for_app(ws_id.clone())).map_err(|e| e.to_string())
    }

    pub(crate) fn human_actor(&self) -> Actor {
        Actor::human("User")
    }

    pub(crate) fn select_entry_ref(&mut self, entry_ref: EntryRef, cx: &mut Context<Self>) {
        self.load_entry_preview_async(entry_ref, cx);
    }
}

impl Render for ContextPanelView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render_context_panel(self, cx)
    }
}
