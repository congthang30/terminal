use ct_core::{
    config::SessionLoadOutcome,
    config_types::{AppConfig, SavedContextState},
    pty::platform::local_clock_hhmm,
    shared_runtime::SharedStateRuntime,
    sysstats::{SysStatsHandle, SysStatsSnapshot},
    views::agents::AgentCliPreset,
};
use gpui::{Context, Entity, MouseButton, Window, div, prelude::*};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, AtomicUsize},
    },
    time::Duration,
};

use crate::{
    app_agents::build_agents_view,
    app_nav::build_menu_view,
    app_workspaces::{WorkspaceRuntime, build_workspace_runtime},
    chrome::render_resize_strips,
    command_palette_render::{build_palette_query, render_command_palette},
    home_view::HomeView,
    nav::{ActivePopover, NavTabId},
    popovers::render_active_popover,
    sidebar_rail::render_sidebar_rail,
    statusbar::{StatusbarProps, render_statusbar},
    theme::{
        FONT_MONO, MARGIN_BOTTOM_WINDOW, RADIUS_WINDOW, SPACE_INSET_X, ThemeTokens, clamp_ui_scale,
        effective_viewport_width, rem_size_for_scale, ui_px as px,
    },
    topbar::render_topbar,
    views::{
        agents_view::AgentsView, docker_view::DockerView, files_view::FilesView, git_view::GitView,
        menu_view::MenuView, ports_view::PortsView, review_view::ReviewView, tasks_view::TasksView,
        terminal_view::TerminalView, text_field::InlineTextField,
    },
};

pub struct CtTerminalApp {
    pub config: AppConfig,
    pub profile_name: String,
    pub workspace_root: String,
    pub active_tab: NavTabId,
    pub active_popover: ActivePopover,
    pub sidebar_open: bool,
    pub palette_open: bool,
    pub palette_selected: Arc<AtomicUsize>,
    pub palette_scroll_reset: Arc<AtomicBool>,
    pub palette_scroll: gpui::ScrollHandle,
    pub palette_query: Entity<InlineTextField>,
    pub theme_id: String,
    pub theme: ThemeTokens,
    pub font_size: u16,
    pub ui_scale_percent: u16,
    pub agent_presets: Vec<AgentCliPreset>,
    pub home_view: Entity<HomeView>,
    pub files_view: Entity<FilesView>,
    pub git_view: Entity<GitView>,
    pub terminal_view: Entity<TerminalView>,
    pub tasks_view: Entity<TasksView>,
    pub docker_view: Entity<DockerView>,
    pub ports_view: Entity<PortsView>,
    pub review_view: Entity<ReviewView>,
    pub agents_view: Entity<AgentsView>,
    pub menu_view: Entity<MenuView>,
    pub(crate) sysstats_handle: SysStatsHandle,
    latest_stats: Arc<Mutex<SysStatsSnapshot>>,
    pub(crate) clock_hhmm: String,
    pub(crate) active_modal: Option<crate::modal_keys::ActiveModal>,
    pub(crate) modal_focus: gpui::FocusHandle,
    pub(crate) prior_modal_focus: Option<gpui::FocusHandle>,
    pub(crate) prior_palette_focus: Option<gpui::FocusHandle>,
    pub(crate) modal_confirm_focused: bool,
    pub(crate) config_recovery_error: Option<String>,
    pub(crate) global_session_protected: bool,
    pub(crate) session_recovery_workspaces: HashSet<String>,
    pub(crate) transient_notice: Option<(String, std::time::Instant)>,
    pub(crate) pending_font_delta: Arc<Mutex<i8>>,
    pub(crate) session_dirty: Arc<AtomicU64>,
    pub(crate) session_save_retry: crate::session_retry::AutosaveRetryTracker,
    pub(crate) global_session_retry: crate::session_retry::AutosaveRetryTracker,
    pub(crate) session_writer: Arc<crate::session_writer::SessionWriteCoordinator>,
    pub(crate) shared_context_state: Option<SavedContextState>,
    pub(crate) shared_runtime: Arc<SharedStateRuntime>,
    pub(crate) cached_workspaces: HashMap<String, WorkspaceRuntime>,
    pub(crate) pending_unloads: HashMap<String, crate::session_writer::PendingUnloadSession>,
}

impl CtTerminalApp {
    pub fn new(
        config: AppConfig,
        session_outcome: SessionLoadOutcome,
        config_load_error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pending_font_delta = Arc::new(Mutex::new(0i8));
        let shared_runtime = crate::app_context::make_shared_runtime();
        let SessionLoadOutcome {
            session,
            global_session_protected,
            recovery_workspaces,
            warning: session_warning,
        } = session_outcome;

        let (ws, theme) =
            build_workspace_runtime(&config, session, &pending_font_delta, &shared_runtime, cx);
        let docker_view = cx.new(|cx| DockerView::new(theme.clone(), cx));
        let ports_view = cx.new(|cx| PortsView::new(theme.clone(), cx));
        let agents_view = build_agents_view(
            ws.profile_name.clone(),
            ws.workspace_root.clone(),
            ws.shared_context.clone(),
            Arc::clone(&shared_runtime),
            &theme,
            cx,
        );
        let menu_view = build_menu_view(&config, &ws.theme_id, &theme, cx);
        if let Some(ref err) = config_load_error {
            let msg = err.clone();
            menu_view.update(cx, |m, cx| m.set_config_load_warning(msg, cx));
        }
        let startup_notice =
            Self::startup_recovery_notice(config_load_error.as_deref(), session_warning.as_deref());
        let (palette_selected, palette_scroll_reset, palette_scroll) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
            gpui::ScrollHandle::new(),
        );
        let palette_query =
            build_palette_query(&palette_selected, &palette_scroll_reset, &theme, cx);
        if let Some(handle) = ws.home_view.read(cx).active_focus_handle(cx) {
            handle.focus(window, cx);
        }
        let (sysstats_handle, latest_stats) = Self::start_sysstats();
        Self::start_background_timers(cx);
        let ui_scale_percent = clamp_ui_scale(config.ui_scale_percent);
        window.set_rem_size(rem_size_for_scale(ui_scale_percent));
        Self {
            config,
            profile_name: ws.profile_name,
            workspace_root: ws.workspace_root,
            active_tab: NavTabId::Home,
            active_popover: ActivePopover::None,
            sidebar_open: false,
            palette_open: false,
            palette_selected,
            palette_scroll_reset,
            palette_scroll,
            palette_query,
            theme_id: ws.theme_id,
            theme,
            font_size: ws.font_size,
            ui_scale_percent,
            agent_presets: Vec::new(),
            home_view: ws.home_view,
            files_view: ws.files_view,
            git_view: ws.git_view,
            terminal_view: ws.terminal_view,
            tasks_view: ws.tasks_view,
            docker_view,
            ports_view,
            review_view: ws.review_view,
            agents_view,
            menu_view,
            sysstats_handle,
            latest_stats,
            clock_hhmm: local_clock_hhmm(),
            active_modal: None,
            modal_focus: cx.focus_handle(),
            prior_modal_focus: None,
            prior_palette_focus: None,
            modal_confirm_focused: false,
            config_recovery_error: config_load_error,
            global_session_protected,
            session_recovery_workspaces: recovery_workspaces.into_iter().collect(),
            transient_notice: startup_notice,
            pending_font_delta,
            session_dirty: ws.session_dirty,
            session_save_retry: ws.session_save_retry,
            global_session_retry: crate::session_retry::AutosaveRetryTracker::default(),
            session_writer: Arc::new(crate::session_writer::SessionWriteCoordinator::default()),
            shared_context_state: ws.shared_context,
            shared_runtime,
            cached_workspaces: HashMap::new(),
            pending_unloads: HashMap::new(),
        }
    }
}

impl Render for CtTerminalApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        window.set_rem_size(rem_size_for_scale(self.ui_scale_percent));
        if self.active_modal.is_some() && !self.modal_focus.is_focused(window) {
            self.capture_prior_focus_if_eligible(window, cx);
            self.modal_focus.focus(window, cx);
        }
        let raw_w = f32::from(window.viewport_size().width);
        let viewport_width = effective_viewport_width(raw_w, self.ui_scale_percent);
        let is_edge_to_edge = window.is_maximized() || window.is_fullscreen();
        let can_toggle_rail = self.can_toggle_rail(window);
        let (status_level, bg_busy) = self.compute_status(cx);
        let stats = self
            .latest_stats
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| self.sysstats_handle.snapshot());
        let active_notice = self
            .transient_notice
            .as_ref()
            .filter(|(_, ts)| ts.elapsed() < Duration::from_secs(4))
            .map(|(m, _)| m.as_str());

        let active_modal_kind = self.active_modal.as_ref().map(|modal| match modal {
            crate::modal_keys::ActiveModal::CloseWindow { busy_count } => Some(*busy_count),
            crate::modal_keys::ActiveModal::ConfigOverwrite { .. } => None,
        });

        let mut body_row = div()
            .flex()
            .flex_1()
            .w_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden();
        if self.sidebar_open && can_toggle_rail {
            body_row = body_row.child(render_sidebar_rail(self, cx));
        }
        body_row = body_row.child(self.render_workspace_content());

        div()
            .id("window-frame")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .font_family(FONT_MONO)
            .bg(self.theme.bg_window)
            .rounded(px(if is_edge_to_edge { 0.0 } else { RADIUS_WINDOW }))
            .when(!is_edge_to_edge, |el| {
                el.border_1().border_color(self.theme.border_window_outer)
            })
            .px(px(SPACE_INSET_X))
            .pb(px(MARGIN_BOTTOM_WINDOW))
            .overflow_hidden()
            .on_key_down(cx.listener(Self::on_global_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.active_popover != ActivePopover::None {
                        this.active_popover = ActivePopover::None;
                        cx.notify();
                    }
                }),
            )
            .child(render_topbar(self, viewport_width, cx))
            .child(body_row)
            .child(render_statusbar(StatusbarProps {
                level: status_level,
                background_busy_count: bg_busy,
                workspace_root: &self.workspace_root,
                notice: active_notice,
                stats: &stats,
                clock_hhmm: &self.clock_hhmm,
                viewport_width,
                theme: &self.theme,
            }))
            .when(!is_edge_to_edge, |el| el.child(render_resize_strips()))
            .when_some(render_active_popover(self, cx), |el, pop| el.child(pop))
            .when(self.palette_open, |el| {
                el.child(render_command_palette(self, can_toggle_rail, cx))
            })
            .when_some(active_modal_kind, |el, kind| match kind {
                Some(busy_count) => el.child(crate::chrome::render_app_close_modal(
                    busy_count,
                    &self.modal_focus,
                    self.modal_confirm_focused,
                    &self.theme,
                    cx,
                )),
                None => {
                    let err = self
                        .config_recovery_error
                        .as_deref()
                        .unwrap_or("invalid config");
                    el.child(crate::chrome::render_config_overwrite_modal(
                        err,
                        &self.modal_focus,
                        self.modal_confirm_focused,
                        &self.theme,
                        cx,
                    ))
                }
            })
    }
}
