use std::sync::{Arc, Mutex};
use std::time::Duration;

use ct_core::config_types::{AppConfig, SessionState};
use ct_core::layout::LayoutPreset;
use ct_core::pty::platform::local_clock_hhmm;
use ct_core::sysstats::{SysStatsHandle, SysStatsSnapshot};
use ct_core::views::agents::AgentCliPreset;
use gpui::{Context, Entity, MouseButton, Window, div, prelude::*, px};

use crate::app_agents::{build_agents_view, build_review_view};
use crate::app_nav::build_menu_view;
use crate::chrome::{render_close_confirm_modal, render_resize_strips};
use crate::home_view::HomeView;
use crate::nav::{ActivePopover, NavTabId};
use crate::popovers::render_active_popover;
use crate::statusbar::{StatusbarProps, render_statusbar};
use crate::theme::{FONT_MONO, MARGIN_BOTTOM_WINDOW, RADIUS_WINDOW, SPACE_INSET_X, ThemeTokens};
use crate::theme_presets::find_theme_preset;
use crate::topbar::render_topbar;
use crate::views::agents_view::AgentsView;
use crate::views::docker_view::DockerView;
use crate::views::files_view::FilesView;
use crate::views::git_view::GitView;
use crate::views::menu_view::MenuView;
use crate::views::ports_view::PortsView;
use crate::views::review_view::ReviewView;
use crate::views::terminal_view::TerminalView;

const STATUS_POLL_TICK: Duration = Duration::from_secs(1);
const SESSION_DEBOUNCE_TICK: Duration = Duration::from_millis(350);

pub struct CtTerminalApp {
    pub config: AppConfig,
    pub profile_name: String,
    pub workspace_root: String,
    pub active_tab: NavTabId,
    pub active_popover: ActivePopover,
    pub theme_id: String,
    pub theme: ThemeTokens,
    pub font_size: u16,
    pub agent_presets: Vec<AgentCliPreset>,
    pub home_view: Entity<HomeView>,
    pub files_view: Entity<FilesView>,
    pub git_view: Entity<GitView>,
    pub terminal_view: Entity<TerminalView>,
    pub docker_view: Entity<DockerView>,
    pub ports_view: Entity<PortsView>,
    pub review_view: Entity<ReviewView>,
    pub agents_view: Entity<AgentsView>,
    pub menu_view: Entity<MenuView>,
    pub(crate) sysstats_handle: SysStatsHandle,
    latest_stats: Arc<Mutex<SysStatsSnapshot>>,
    clock_hhmm: String,
    pub(crate) close_confirm_busy: Option<usize>,
    pub(crate) pending_font_delta: Arc<Mutex<i8>>,
    pub(crate) session_dirty: Arc<Mutex<bool>>,
}

impl CtTerminalApp {
    pub fn new(
        config: AppConfig,
        session: SessionState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let initial_theme_spec =
            find_theme_preset(session.theme.as_deref().unwrap_or(&config.theme));
        let theme_id = initial_theme_spec.id.to_string();
        let theme = ThemeTokens::from_preset(initial_theme_spec);
        let font_size = session.font_size.unwrap_or(config.font_size);
        let workspace_root = session.workspace_root.clone();
        let profile_name = session.active_workspace.clone();
        let preset = LayoutPreset::parse(&session.layout_preset);

        let session_dirty = Arc::new(Mutex::new(false));
        let pending_font_delta = Arc::new(Mutex::new(0i8));

        let home_dirty = Arc::clone(&session_dirty);
        let home_delta = Arc::clone(&pending_font_delta);
        let home_view = cx.new(|cx| {
            HomeView::new(
                session.panes,
                preset,
                session.main_split_ratio,
                Some(session.focused_pane_id),
                font_size,
                workspace_root.clone(),
                config.shortcuts.clone(),
                theme.clone(),
                Some(Arc::new(move || {
                    if let Ok(mut g) = home_dirty.lock() {
                        *g = true;
                    }
                })),
                Some(Arc::new(move |d| {
                    if let Ok(mut g) = home_delta.lock() {
                        *g = g.saturating_add(d);
                    }
                })),
                cx,
            )
        });

        let term_dirty = Arc::clone(&session_dirty);
        let term_delta = Arc::clone(&pending_font_delta);
        let saved_terminal = session.terminal;
        let terminal_view = cx.new(|cx| {
            TerminalView::new(
                saved_terminal,
                font_size,
                workspace_root.clone(),
                config.shortcuts.clone(),
                theme.clone(),
                Some(Arc::new(move || {
                    if let Ok(mut g) = term_dirty.lock() {
                        *g = true;
                    }
                })),
                Some(Arc::new(move |d| {
                    if let Ok(mut g) = term_delta.lock() {
                        *g = g.saturating_add(d);
                    }
                })),
                cx,
            )
        });

        let files_view = cx.new(|cx| FilesView::new(workspace_root.clone(), theme.clone(), cx));
        let git_view = cx.new(|cx| GitView::new(workspace_root.clone(), theme.clone(), cx));
        let docker_view = cx.new(|cx| DockerView::new(theme.clone(), cx));
        let ports_view = cx.new(|cx| PortsView::new(theme.clone(), cx));
        let review_view = build_review_view(
            profile_name.clone(),
            workspace_root.clone(),
            config.workspaces.clone(),
            session.review,
            theme.clone(),
            Arc::clone(&session_dirty),
            cx,
        );
        let agents_view = build_agents_view(&theme, cx);
        let menu_view = build_menu_view(&config, &theme_id, &theme, cx);

        if let Some(handle) = home_view.read(cx).active_focus_handle(cx) {
            handle.focus(window, cx);
        }

        let mut sysstats_handle = SysStatsHandle::new();
        let latest_stats = Arc::new(Mutex::new(sysstats_handle.snapshot()));
        let stats_sink = Arc::clone(&latest_stats);
        sysstats_handle.start_poller(move |snap| {
            if let Ok(mut guard) = stats_sink.lock() {
                *guard = snap;
            }
        });

        cx.spawn(async move |this, cx| {
            let mut tick_count: u64 = 0;
            loop {
                cx.background_executor().timer(STATUS_POLL_TICK).await;
                tick_count = tick_count.wrapping_add(1);
                let keep_going = this.update(cx, |app, cx| {
                    app.clock_hhmm = local_clock_hhmm();
                    if tick_count % 2 == 1 {
                        app.poll_agents_now(cx);
                    }
                    cx.notify();
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(SESSION_DEBOUNCE_TICK).await;
                let keep_going = this.update(cx, |app, cx| {
                    app.drain_pending_font_delta(cx);
                    app.flush_session_if_dirty(cx);
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            config,
            profile_name,
            workspace_root,
            active_tab: NavTabId::Home,
            active_popover: ActivePopover::None,
            theme_id,
            theme,
            font_size,
            agent_presets: Vec::new(),
            home_view,
            files_view,
            git_view,
            terminal_view,
            docker_view,
            ports_view,
            review_view,
            agents_view,
            menu_view,
            sysstats_handle,
            latest_stats,
            clock_hhmm: local_clock_hhmm(),
            close_confirm_busy: None,
            pending_font_delta,
            session_dirty,
        }
    }
}

impl Render for CtTerminalApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (status_level, bg_busy) = self.compute_status(cx);
        let stats = self
            .latest_stats
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| self.sysstats_handle.snapshot());

        let mut frame = div()
            .id("window-frame")
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .font_family(FONT_MONO)
            .bg(self.theme.bg_window)
            .rounded(px(RADIUS_WINDOW))
            .border_1()
            .border_color(self.theme.border_window_outer)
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
            .child(render_topbar(self, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .w_full()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.render_workspace_content()),
            )
            .child(render_statusbar(StatusbarProps {
                level: status_level,
                background_busy_count: bg_busy,
                workspace_root: &self.workspace_root,
                stats: &stats,
                clock_hhmm: &self.clock_hhmm,
                theme: &self.theme,
            }))
            .child(render_resize_strips());

        if let Some(popover) = render_active_popover(self, cx) {
            frame = frame.child(popover);
        }

        if let Some(busy_count) = self.close_confirm_busy {
            let entity = cx.entity();
            let entity_confirm = entity.clone();
            frame = frame.child(render_close_confirm_modal(
                busy_count,
                &self.theme,
                move |_, cx| {
                    entity.update(cx, |app, cx| {
                        app.close_confirm_busy = None;
                        cx.notify();
                    });
                },
                move |window, cx| {
                    entity_confirm.update(cx, |app, cx| app.force_quit(window, cx));
                },
            ));
        }
        frame
    }
}
