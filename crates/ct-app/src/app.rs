use std::sync::{Arc, Mutex};
use std::time::Duration;

use ct_core::config_types::{AppConfig, SessionState};
use ct_core::layout::LayoutPreset;
use ct_core::pty::platform::local_clock_hhmm;
use ct_core::sysstats::{SysStatsHandle, SysStatsSnapshot};
use ct_core::views::agents::{AgentCliPreset, list_agent_presets};
use gpui::{Context, Entity, MouseButton, Window, div, prelude::*, px};

use crate::chrome::{render_close_confirm_modal, render_resize_strips};
use crate::home_view::HomeView;
use crate::nav::{ActivePopover, NavTabId};
use crate::placeholder_view::render_placeholder_view;
use crate::popovers::render_active_popover;
use crate::statusbar::{AppStatusLevel, StatusbarProps, render_statusbar};
use crate::theme::{FONT_MONO, MARGIN_BOTTOM_WINDOW, RADIUS_WINDOW, SPACE_INSET_X, ThemeTokens};
use crate::topbar::render_topbar;

const STATUS_POLL_TICK: Duration = Duration::from_secs(1);

pub struct CtTerminalApp {
    pub config: AppConfig,
    pub profile_name: String,
    pub workspace_root: String,
    pub active_tab: NavTabId,
    pub active_popover: ActivePopover,
    pub theme: ThemeTokens,
    pub font_size: u16,
    pub agent_presets: Vec<AgentCliPreset>,
    pub home_view: Entity<HomeView>,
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
        let theme = ThemeTokens::cyan_neon();
        let font_size = session.font_size.unwrap_or(config.font_size);
        let workspace_root = session.workspace_root.clone();
        let profile_name = session.active_workspace.clone();
        let preset = LayoutPreset::parse(&session.layout_preset);

        let session_dirty = Arc::new(Mutex::new(false));
        let dirty_flag = Arc::clone(&session_dirty);
        let pending_font_delta = Arc::new(Mutex::new(0i8));
        let delta_sink = Arc::clone(&pending_font_delta);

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
                    if let Ok(mut guard) = dirty_flag.lock() {
                        *guard = true;
                    }
                })),
                Some(Arc::new(move |delta| {
                    if let Ok(mut guard) = delta_sink.lock() {
                        *guard = guard.saturating_add(delta);
                    }
                })),
                cx,
            )
        });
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
            loop {
                cx.background_executor().timer(STATUS_POLL_TICK).await;
                let keep_going = this.update(cx, |app, cx| {
                    app.clock_hhmm = local_clock_hhmm();
                    app.drain_pending_font_delta(cx);
                    app.flush_session_if_dirty(cx);
                    cx.notify();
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
            theme,
            font_size,
            agent_presets: Vec::new(),
            home_view,
            sysstats_handle,
            latest_stats,
            clock_hhmm: local_clock_hhmm(),
            close_confirm_busy: None,
            pending_font_delta,
            session_dirty,
        }
    }

    pub fn select_tab(&mut self, tab: NavTabId, window: &mut Window, cx: &mut Context<Self>) {
        self.active_popover = ActivePopover::None;
        self.active_tab = tab;
        if tab == NavTabId::Home
            && let Some(handle) = self.home_view.read(cx).active_focus_handle(cx)
        {
            handle.focus(window, cx);
        }
        cx.notify();
    }

    pub fn toggle_profile_popover(&mut self, cx: &mut Context<Self>) {
        self.active_popover = if self.active_popover == ActivePopover::Profile {
            ActivePopover::None
        } else {
            ActivePopover::Profile
        };
        cx.notify();
    }

    pub fn toggle_layout_popover(&mut self, cx: &mut Context<Self>) {
        self.active_popover = if self.active_popover == ActivePopover::Layout {
            ActivePopover::None
        } else {
            ActivePopover::Layout
        };
        cx.notify();
    }

    pub fn handle_add_button(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        if self.active_popover == ActivePopover::AgentPicker {
            self.active_popover = ActivePopover::None;
        } else {
            self.agent_presets = list_agent_presets();
            self.active_popover = ActivePopover::AgentPicker;
        }
        cx.notify();
    }

    pub fn active_layout_preset(&self, cx: &gpui::App) -> LayoutPreset {
        self.home_view.read(cx).layout_preset
    }

    fn compute_status(&self, cx: &gpui::App) -> (AppStatusLevel, usize) {
        let home_busy = self.home_view.read(cx).busy_pane_count(cx);
        let home_err = self.home_view.read(cx).has_error(cx);
        if self.active_tab == NavTabId::Home {
            let level = if home_err {
                AppStatusLevel::Error
            } else if home_busy > 0 {
                AppStatusLevel::Busy
            } else {
                AppStatusLevel::Ready
            };
            (level, 0)
        } else {
            (AppStatusLevel::Ready, home_busy)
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

        let workspace_content = if self.active_tab == NavTabId::Home {
            self.home_view.clone().into_any_element()
        } else {
            let spec = self.active_tab.spec();
            render_placeholder_view(spec.digit, spec.label, &self.theme).into_any_element()
        };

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
                    .child(workspace_content),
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
