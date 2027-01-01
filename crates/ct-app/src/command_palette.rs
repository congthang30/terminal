use std::sync::atomic::Ordering;

use ct_core::{config_types::ShortcutsConfig, layout::LayoutPreset};
use gpui::{Context, Focusable, Window};

use crate::{
    app::CtTerminalApp,
    nav::{NAV_TABS, NavTabId},
    theme::can_toggle_rail_for_viewport,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteCommand {
    SwitchTab(NavTabId),
    ToggleRail,
    OpenAgentLauncher,
    ApplyLayout(LayoutPreset),
    NextWaitingAgent,
    FontZoomIn,
    FontZoomOut,
    FontZoomReset,
    RetrySaveSession,
}

#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub command: PaletteCommand,
    pub label: String,
    pub category: &'static str,
    pub shortcut: String,
}

pub fn all_palette_commands(
    can_toggle_rail: bool,
    shortcuts: &ShortcutsConfig,
) -> Vec<PaletteItem> {
    let mut items: Vec<PaletteItem> = NAV_TABS
        .iter()
        .map(|t| PaletteItem {
            command: PaletteCommand::SwitchTab(t.id),
            label: format!("Go to {} · {}", t.digit, t.label),
            category: "Navigation",
            shortcut: match t.digit {
                "1" => shortcuts.view_1.clone(),
                "2" => shortcuts.view_2.clone(),
                "3" => shortcuts.view_3.clone(),
                "4" => shortcuts.view_4.clone(),
                "5" => shortcuts.view_5.clone(),
                "6" => shortcuts.view_6.clone(),
                "7" => shortcuts.view_7.clone(),
                "8" => shortcuts.view_8.clone(),
                "9" => shortcuts.view_9.clone(),
                _ => shortcuts.view_0.clone(),
            },
        })
        .collect();
    use LayoutPreset as L;
    use PaletteCommand as C;
    let sc = shortcuts;
    let mut defs: Vec<(C, &str, &'static str, &str)> = Vec::new();
    if can_toggle_rail {
        defs.push((C::ToggleRail, "Toggle Workspace Rail", "Workspace", ""));
    }
    defs.extend([
        (
            C::OpenAgentLauncher,
            "Launch AI Agent / New Pane",
            "Agents",
            sc.new_pane.as_str(),
        ),
        (
            C::NextWaitingAgent,
            "Jump to Next Waiting Agent",
            "Agents",
            sc.next_waiting_agent.as_str(),
        ),
        (C::ApplyLayout(L::Columns), "Layout: Columns", "Layout", ""),
        (C::ApplyLayout(L::Grid2x2), "Layout: Grid 2×2", "Layout", ""),
        (
            C::ApplyLayout(L::MainStack),
            "Layout: Main + Stack",
            "Layout",
            "",
        ),
        (C::ApplyLayout(L::Single), "Layout: Single", "Layout", ""),
        (
            C::FontZoomIn,
            "Zoom In (App & Terminal)",
            "View",
            sc.zoom_in.as_str(),
        ),
        (
            C::FontZoomOut,
            "Zoom Out (App & Terminal)",
            "View",
            sc.zoom_out.as_str(),
        ),
        (
            C::FontZoomReset,
            "Reset Zoom (App & Terminal)",
            "View",
            sc.zoom_reset.as_str(),
        ),
        (C::RetrySaveSession, "Retry Save Session", "Workspace", ""),
    ]);
    items.extend(defs.into_iter().map(|(c, l, cat, s)| PaletteItem {
        command: c,
        label: l.into(),
        category: cat,
        shortcut: s.into(),
    }));
    items
}

pub fn filter_palette_commands(
    query: &str,
    can_toggle_rail: bool,
    shortcuts: &ShortcutsConfig,
) -> Vec<PaletteItem> {
    let q = query.trim().to_ascii_lowercase();
    let all = all_palette_commands(can_toggle_rail, shortcuts);
    if q.is_empty() {
        return all;
    }
    all.into_iter()
        .filter(|item| {
            item.label.to_ascii_lowercase().contains(&q)
                || item.category.to_ascii_lowercase().contains(&q)
                || item.shortcut.to_ascii_lowercase().contains(&q)
        })
        .collect()
}

impl CtTerminalApp {
    pub(crate) fn can_toggle_rail(&self, window: &Window) -> bool {
        can_toggle_rail_for_viewport(
            f32::from(window.viewport_size().width),
            self.ui_scale_percent,
        )
    }

    pub fn toggle_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_open = !self.palette_open;
        self.palette_selected.store(0, Ordering::Release);
        self.palette_scroll.scroll_to_item(0);
        self.palette_query.update(cx, |f, cx| f.clear(cx));
        if self.palette_open {
            let palette_focus = self.palette_query.read(cx).focus_handle(cx);
            if let Some(prev) = window.focused(cx)
                && crate::modal_keys::should_capture_prior_focus(
                    &prev,
                    &self.modal_focus,
                    &palette_focus,
                )
            {
                self.prior_palette_focus = Some(prev);
            }
            palette_focus.focus(window, cx);
        } else if let Some(prev) = self.prior_palette_focus.take() {
            prev.focus(window, cx);
        } else {
            self.restore_active_tab_focus(window, cx);
        }
        cx.notify();
    }

    pub fn close_command_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette_open {
            return;
        }
        self.palette_open = false;
        self.palette_selected.store(0, Ordering::Release);
        if let Some(prev) = self.prior_palette_focus.take() {
            prev.focus(window, cx);
        } else {
            self.restore_active_tab_focus(window, cx);
        }
        cx.notify();
    }

    pub fn execute_palette_command(
        &mut self,
        cmd: PaletteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.palette_selected.store(0, Ordering::Release);
        self.prior_palette_focus = None;
        match cmd {
            PaletteCommand::SwitchTab(tab) => return self.select_tab(tab, window, cx),
            PaletteCommand::OpenAgentLauncher => return self.handle_add_button(window, cx),
            PaletteCommand::ApplyLayout(p) => return self.apply_layout_preset(p, window, cx),
            PaletteCommand::NextWaitingAgent => return self.jump_to_next_waiting_agent(window, cx),
            PaletteCommand::ToggleRail if self.can_toggle_rail(window) => {
                self.toggle_sidebar_rail(cx);
            }
            PaletteCommand::ToggleRail => {}
            PaletteCommand::FontZoomIn => self.adjust_font_size(1, cx),
            PaletteCommand::FontZoomOut => self.adjust_font_size(-1, cx),
            PaletteCommand::FontZoomReset => self.reset_zoom(cx),
            PaletteCommand::RetrySaveSession => self.retry_save_session_now(cx),
        }
        self.restore_active_tab_focus(window, cx);
        cx.notify();
    }

    pub(crate) fn restore_active_tab_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let focus = match self.active_tab {
            NavTabId::Home => self.home_view.read(cx).active_focus_handle(cx),
            NavTabId::Terminal => self.terminal_view.read(cx).active_focus_handle(cx),
            _ => None,
        };
        if let Some(handle) = focus {
            handle.focus(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_palette_commands_by_label_and_shortcut() {
        let mut sc = ShortcutsConfig::default();
        assert!(all_palette_commands(true, &sc).len() >= 19);
        assert!(
            all_palette_commands(true, &sc)
                .iter()
                .any(|i| i.command == PaletteCommand::ToggleRail)
        );
        assert!(
            !all_palette_commands(false, &sc)
                .iter()
                .any(|i| i.command == PaletteCommand::ToggleRail)
        );
        let agents = filter_palette_commands("agents", true, &sc);
        assert!(
            agents
                .iter()
                .any(|i| i.command == PaletteCommand::SwitchTab(NavTabId::Agents))
        );
        let alt0 = filter_palette_commands("alt+0", false, &sc);
        assert_eq!(alt0.len(), 1);
        assert_eq!(alt0[0].command, PaletteCommand::SwitchTab(NavTabId::Menu));

        sc.zoom_reset = "Ctrl+Alt+9".to_string();
        let custom_reset = filter_palette_commands("ctrl+alt+9", true, &sc);
        assert_eq!(custom_reset.len(), 1);
        assert_eq!(custom_reset[0].command, PaletteCommand::FontZoomReset);
        assert!(filter_palette_commands("ctrl+0", true, &sc).is_empty());
    }

    #[test]
    fn zoomed_viewport_breakpoint_keeps_palette_commands_in_sync() {
        let sc = ShortcutsConfig::default();
        let zoomed_in = can_toggle_rail_for_viewport(1440.0, 125);
        assert!(!zoomed_in);
        let items_in = filter_palette_commands("", zoomed_in, &sc);
        assert!(
            items_in
                .iter()
                .all(|i| i.command != PaletteCommand::ToggleRail)
        );

        let zoomed_out = can_toggle_rail_for_viewport(1100.0, 80);
        assert!(zoomed_out);
        let items_out = filter_palette_commands("", zoomed_out, &sc);
        assert!(
            items_out
                .iter()
                .any(|i| i.command == PaletteCommand::ToggleRail)
        );
    }
}
