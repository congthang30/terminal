use std::sync::Arc;

use ct_core::config_types::AppConfig;
use ct_core::layout::LayoutPreset;
use ct_core::views::agents::list_agent_presets;
use gpui::{Context, Entity, Window, prelude::*};

use crate::app::CtTerminalApp;
use crate::nav::{ActivePopover, NavTabId};
use crate::statusbar::AppStatusLevel;
use crate::theme::{
    MAX_TERM_FONT_SIZE, MAX_UI_SCALE_PERCENT, MIN_TERM_FONT_SIZE, MIN_UI_SCALE_PERCENT, ThemeTokens,
};
use crate::theme_presets::find_theme_preset;
use crate::views::menu_view::MenuView;

pub(crate) fn build_menu_view(
    config: &AppConfig,
    theme_id: &str,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> Entity<MenuView> {
    let weak_theme = cx.weak_entity();
    let weak_save = cx.weak_entity();
    let cfg = config.clone();
    let tid = theme_id.to_string();
    let t = theme.clone();
    cx.new(|cx| {
        MenuView::new(
            cfg,
            tid,
            t,
            Arc::new(move |next_id, cx| {
                let weak = weak_theme.clone();
                // WHY: defer avoids re-entrantly updating MenuView while its click listener holds the borrow.
                cx.defer(move |cx| {
                    if let Err(err) = weak.update(cx, |app, cx| app.apply_theme(&next_id, cx)) {
                        tracing::debug!(error = %err, "theme update dropped");
                    }
                });
            }),
            Arc::new(move |next_cfg, cx| {
                let weak = weak_save.clone();
                // WHY: defer avoids re-entrantly borrowing MenuView while save_draft holds &mut self.
                cx.defer(move |cx| {
                    if let Err(err) = weak.update(cx, |app, cx| {
                        app.request_save_config(next_cfg, cx);
                    }) {
                        tracing::debug!(error = %err, "config save dropped");
                    }
                });
            }),
            cx,
        )
    })
}

impl CtTerminalApp {
    pub fn select_tab(&mut self, tab: NavTabId, window: &mut Window, cx: &mut Context<Self>) {
        self.active_popover = ActivePopover::None;
        self.active_tab = tab;
        self.docker_view
            .update(cx, |v, cx| v.set_visible(tab == NavTabId::Docker, cx));
        self.ports_view
            .update(cx, |v, cx| v.set_visible(tab == NavTabId::Ports, cx));
        if tab == NavTabId::Git {
            self.git_view.update(cx, |v, cx| v.refresh(cx));
        } else if tab == NavTabId::Tasks {
            self.tasks_view.update(cx, |v, cx| v.rescan(cx));
        } else if tab == NavTabId::Review {
            self.review_view.update(cx, |v, cx| v.refresh(cx));
        } else if tab == NavTabId::Agents {
            self.poll_agents_now(cx);
        }
        let focus = match tab {
            NavTabId::Home => self.home_view.read(cx).active_focus_handle(cx),
            NavTabId::Terminal => self.terminal_view.read(cx).active_focus_handle(cx),
            _ => None,
        };
        if let Some(handle) = focus {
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

    pub fn toggle_nav_overflow_popover(&mut self, cx: &mut Context<Self>) {
        self.active_popover = if self.active_popover == ActivePopover::NavOverflow {
            ActivePopover::None
        } else {
            ActivePopover::NavOverflow
        };
        cx.notify();
    }

    pub fn toggle_sidebar_rail(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        cx.notify();
    }

    pub fn handle_add_button(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_tab == NavTabId::Terminal {
            self.active_popover = ActivePopover::None;
            self.terminal_view
                .update(cx, |t, cx| t.add_group(window, cx));
            cx.notify();
            return;
        }
        if self.active_popover == ActivePopover::AgentPicker {
            self.active_popover = ActivePopover::None;
        } else {
            self.agent_presets = list_agent_presets();
            self.active_popover = ActivePopover::AgentPicker;
        }
        cx.notify();
    }

    pub fn active_layout_preset(&self, cx: &gpui::App) -> LayoutPreset {
        if self.active_tab == NavTabId::Terminal {
            self.terminal_view.read(cx).layout_preset
        } else {
            self.home_view.read(cx).layout_preset
        }
    }

    pub(crate) fn compute_status(&self, cx: &gpui::App) -> (AppStatusLevel, usize) {
        let home_busy = self.home_view.read(cx).busy_pane_count(cx);
        let home_err = self.home_view.read(cx).has_error(cx);
        let term_busy = self.terminal_view.read(cx).busy_pane_count(cx);
        let term_err = self.terminal_view.read(cx).has_error(cx);
        let (level, active_bg) =
            compute_active_view_status(self.active_tab, home_busy, home_err, term_busy, term_err);
        (level, active_bg + self.cached_busy_panes(cx))
    }

    pub(crate) fn sync_shared_views_theme(&mut self, cx: &mut Context<Self>) {
        let preset = find_theme_preset(&self.theme_id);
        let next = ThemeTokens::from_preset(preset);
        self.theme_id = preset.id.to_string();
        self.theme = next.clone();
        self.config.theme = self.theme_id.clone();
        let id = self.theme_id.clone();
        self.docker_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.ports_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.agents_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.menu_view
            .update(cx, |v, cx| v.set_theme(id, next.clone(), cx));
        self.palette_query.update(cx, |f, cx| f.set_theme(next, cx));
    }

    pub fn apply_theme(&mut self, theme_id: &str, cx: &mut Context<Self>) {
        self.theme_id = theme_id.to_string();
        self.sync_shared_views_theme(cx);
        let next = self.theme.clone();
        self.home_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.terminal_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.files_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.git_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.tasks_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.review_view.update(cx, |v, cx| v.set_theme(next, cx));
        self.mark_session_dirty();
        cx.notify();
    }

    pub fn apply_saved_config(&mut self, next: AppConfig, cx: &mut Context<Self>) {
        let theme_changed = next.theme != self.theme_id;
        let next_font = next.font_size.clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE);
        let font_changed = next_font != self.font_size;
        self.ui_scale_percent = next
            .ui_scale_percent
            .clamp(MIN_UI_SCALE_PERCENT, MAX_UI_SCALE_PERCENT);
        self.profile_name = next.profile_name.clone();
        self.workspace_root = next.workspace_root.clone();
        self.home_view.update(cx, |h, cx| {
            h.set_workspace_root(next.workspace_root.clone());
            h.set_shortcuts(next.shortcuts.clone(), cx);
        });
        self.terminal_view.update(cx, |t, cx| {
            t.set_workspace_root(next.workspace_root.clone());
            t.set_shortcuts(next.shortcuts.clone(), cx);
        });
        self.files_view.update(cx, |v, cx| {
            v.set_workspace_root(next.workspace_root.clone(), cx)
        });
        self.git_view.update(cx, |v, cx| {
            v.set_workspace_root(next.workspace_root.clone(), cx)
        });
        self.tasks_view.update(cx, |v, cx| {
            v.set_workspace_root(next.workspace_root.clone(), cx)
        });
        self.review_view
            .update(cx, |v, cx| v.set_workspaces(next.workspaces.clone(), cx));
        self.config = next;
        if font_changed {
            self.font_size = next_font;
            self.home_view
                .update(cx, |h, cx| h.set_font_size(next_font, cx));
            self.terminal_view
                .update(cx, |t, cx| t.set_font_size(next_font, cx));
        }
        if theme_changed {
            let target_theme = self.config.theme.clone();
            self.apply_theme(&target_theme, cx);
        }
        self.mark_session_dirty();
        cx.notify();
    }

    pub(crate) fn render_workspace_content(&self) -> gpui::AnyElement {
        match self.active_tab {
            NavTabId::Home => self.home_view.clone().into_any_element(),
            NavTabId::Files => self.files_view.clone().into_any_element(),
            NavTabId::Git => self.git_view.clone().into_any_element(),
            NavTabId::Terminal => self.terminal_view.clone().into_any_element(),
            NavTabId::Tasks => self.tasks_view.clone().into_any_element(),
            NavTabId::Docker => self.docker_view.clone().into_any_element(),
            NavTabId::Ports => self.ports_view.clone().into_any_element(),
            NavTabId::Review => self.review_view.clone().into_any_element(),
            NavTabId::Agents => self.agents_view.clone().into_any_element(),
            NavTabId::Menu => self.menu_view.clone().into_any_element(),
        }
    }
}

pub(crate) fn compute_active_view_status(
    active_tab: NavTabId,
    home_busy: usize,
    home_err: bool,
    term_busy: usize,
    term_err: bool,
) -> (AppStatusLevel, usize) {
    match active_tab {
        NavTabId::Home => (level_from(home_err, home_busy), term_busy),
        NavTabId::Terminal => (level_from(term_err, term_busy), home_busy),
        _ => (AppStatusLevel::Ready, home_busy + term_busy),
    }
}

fn level_from(has_error: bool, busy_count: usize) -> AppStatusLevel {
    if has_error {
        AppStatusLevel::Error
    } else if busy_count > 0 {
        AppStatusLevel::Busy
    } else {
        AppStatusLevel::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_view_status_ignores_hidden_busy_and_reports_bg_count() {
        assert_eq!(
            compute_active_view_status(NavTabId::Home, 0, false, 2, false),
            (AppStatusLevel::Ready, 2)
        );
        assert_eq!(
            compute_active_view_status(NavTabId::Home, 1, false, 1, false),
            (AppStatusLevel::Busy, 1)
        );
        assert_eq!(
            compute_active_view_status(NavTabId::Terminal, 0, false, 0, true),
            (AppStatusLevel::Error, 0)
        );
        assert_eq!(
            compute_active_view_status(NavTabId::Files, 1, true, 2, true),
            (AppStatusLevel::Ready, 3)
        );
    }
}
