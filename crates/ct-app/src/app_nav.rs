use ct_core::layout::LayoutPreset;
use ct_core::views::agents::list_agent_presets;
use gpui::{Context, Window, prelude::*};

use crate::app::CtTerminalApp;
use crate::nav::{ActivePopover, NavTabId};
use crate::placeholder_view::render_placeholder_view;
use crate::statusbar::AppStatusLevel;
use crate::theme::ThemeTokens;
use crate::theme_presets::find_theme_preset;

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
        compute_active_view_status(self.active_tab, home_busy, home_err, term_busy, term_err)
    }

    pub fn apply_theme(&mut self, theme_id: &str, cx: &mut Context<Self>) {
        let preset = find_theme_preset(theme_id);
        let next = ThemeTokens::from_preset(preset);
        self.theme_id = preset.id.to_string();
        self.theme = next.clone();
        self.home_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.terminal_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.files_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.git_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.docker_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.ports_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.menu_view
            .update(cx, |v, cx| v.set_theme(self.theme_id.clone(), next, cx));
        self.mark_session_dirty();
        cx.notify();
    }

    pub(crate) fn render_workspace_content(&self) -> gpui::AnyElement {
        match self.active_tab {
            NavTabId::Home => self.home_view.clone().into_any_element(),
            NavTabId::Files => self.files_view.clone().into_any_element(),
            NavTabId::Git => self.git_view.clone().into_any_element(),
            NavTabId::Terminal => self.terminal_view.clone().into_any_element(),
            NavTabId::Docker => self.docker_view.clone().into_any_element(),
            NavTabId::Ports => self.ports_view.clone().into_any_element(),
            NavTabId::Menu => self.menu_view.clone().into_any_element(),
            other => {
                let spec = other.spec();
                render_placeholder_view(spec.digit, spec.label, &self.theme).into_any_element()
            }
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
