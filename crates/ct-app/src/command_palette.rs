use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ct_core::layout::LayoutPreset;
use gpui::{Context, Entity, Focusable, Window, prelude::*};

use crate::app::CtTerminalApp;
use crate::nav::{NAV_TABS, NavTabId};
use crate::theme::{ThemeTokens, can_toggle_rail_for_viewport};
use crate::views::text_field::InlineTextField;

pub(crate) fn build_palette_query(
    selected: &Arc<AtomicUsize>,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> Entity<InlineTextField> {
    let sel = Arc::clone(selected);
    cx.new(|cx| {
        InlineTextField::new(
            "command-palette-input",
            "Type a command or route…",
            theme.clone(),
            Some(Arc::new(move |_| sel.store(0, Ordering::Release))),
            None,
            cx,
        )
    })
}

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
}

#[derive(Debug, Clone)]
pub struct PaletteItem {
    pub command: PaletteCommand,
    pub label: String,
    pub category: &'static str,
    pub shortcut: &'static str,
}

pub fn all_palette_commands(can_toggle_rail: bool) -> Vec<PaletteItem> {
    let mut items: Vec<PaletteItem> = NAV_TABS
        .iter()
        .map(|t| PaletteItem {
            command: PaletteCommand::SwitchTab(t.id),
            label: format!("Go to {} · {}", t.digit, t.label),
            category: "Navigation",
            shortcut: match t.digit {
                "1" => "Alt+1",
                "2" => "Alt+2",
                "3" => "Alt+3",
                "4" => "Alt+4",
                "5" => "Alt+5",
                "6" => "Alt+6",
                "7" => "Alt+7",
                "8" => "Alt+8",
                "9" => "Alt+9",
                _ => "Alt+0",
            },
        })
        .collect();
    if can_toggle_rail {
        items.push(PaletteItem {
            command: PaletteCommand::ToggleRail,
            label: "Toggle Workspace Rail".into(),
            category: "Workspace",
            shortcut: "",
        });
    }
    items.extend([
        PaletteItem {
            command: PaletteCommand::OpenAgentLauncher,
            label: "Launch AI Agent / New Pane".into(),
            category: "Agents",
            shortcut: "Ctrl+Shift+T",
        },
        PaletteItem {
            command: PaletteCommand::NextWaitingAgent,
            label: "Jump to Next Waiting Agent".into(),
            category: "Agents",
            shortcut: "Ctrl+Shift+A",
        },
        PaletteItem {
            command: PaletteCommand::ApplyLayout(LayoutPreset::Columns),
            label: "Layout: Columns".into(),
            category: "Layout",
            shortcut: "",
        },
        PaletteItem {
            command: PaletteCommand::ApplyLayout(LayoutPreset::Grid2x2),
            label: "Layout: Grid 2×2".into(),
            category: "Layout",
            shortcut: "",
        },
        PaletteItem {
            command: PaletteCommand::ApplyLayout(LayoutPreset::MainStack),
            label: "Layout: Main + Stack".into(),
            category: "Layout",
            shortcut: "",
        },
        PaletteItem {
            command: PaletteCommand::ApplyLayout(LayoutPreset::Single),
            label: "Layout: Single".into(),
            category: "Layout",
            shortcut: "",
        },
        PaletteItem {
            command: PaletteCommand::FontZoomIn,
            label: "Zoom In (App & Terminal)".into(),
            category: "View",
            shortcut: "Ctrl+=",
        },
        PaletteItem {
            command: PaletteCommand::FontZoomOut,
            label: "Zoom Out (App & Terminal)".into(),
            category: "View",
            shortcut: "Ctrl+-",
        },
        PaletteItem {
            command: PaletteCommand::FontZoomReset,
            label: "Reset Zoom (App & Terminal)".into(),
            category: "View",
            shortcut: "Ctrl+0",
        },
    ]);
    items
}

pub fn filter_palette_commands(query: &str, can_toggle_rail: bool) -> Vec<PaletteItem> {
    let q = query.trim().to_ascii_lowercase();
    let all = all_palette_commands(can_toggle_rail);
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
        self.palette_query.update(cx, |f, cx| f.clear(cx));
        if self.palette_open {
            let handle = self.palette_query.read(cx).focus_handle(cx);
            handle.focus(window, cx);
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
        self.restore_active_tab_focus(window, cx);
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
        match cmd {
            PaletteCommand::SwitchTab(tab) => self.select_tab(tab, window, cx),
            PaletteCommand::ToggleRail => {
                if self.can_toggle_rail(window) {
                    self.toggle_sidebar_rail(cx);
                }
                self.restore_active_tab_focus(window, cx);
            }
            PaletteCommand::OpenAgentLauncher => self.handle_add_button(window, cx),
            PaletteCommand::ApplyLayout(preset) => self.apply_layout_preset(preset, window, cx),
            PaletteCommand::NextWaitingAgent => self.jump_to_next_waiting_agent(window, cx),
            PaletteCommand::FontZoomIn => {
                self.adjust_font_size(1, cx);
                self.restore_active_tab_focus(window, cx);
            }
            PaletteCommand::FontZoomOut => {
                self.adjust_font_size(-1, cx);
                self.restore_active_tab_focus(window, cx);
            }
            PaletteCommand::FontZoomReset => {
                self.reset_zoom(cx);
                self.restore_active_tab_focus(window, cx);
            }
        }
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
        assert!(all_palette_commands(true).len() >= 19);
        assert!(
            all_palette_commands(true)
                .iter()
                .any(|i| i.command == PaletteCommand::ToggleRail)
        );
        assert!(
            !all_palette_commands(false)
                .iter()
                .any(|i| i.command == PaletteCommand::ToggleRail)
        );
        let agents = filter_palette_commands("agents", true);
        assert!(
            agents
                .iter()
                .any(|i| i.command == PaletteCommand::SwitchTab(NavTabId::Agents))
        );
        let alt0 = filter_palette_commands("alt+0", false);
        assert_eq!(alt0.len(), 1);
        assert_eq!(alt0[0].command, PaletteCommand::SwitchTab(NavTabId::Menu));
    }

    #[test]
    fn zoomed_viewport_breakpoint_keeps_palette_commands_in_sync() {
        let zoomed_in = can_toggle_rail_for_viewport(1440.0, 125);
        assert!(!zoomed_in);
        let items_in = filter_palette_commands("", zoomed_in);
        assert!(
            items_in
                .iter()
                .all(|i| i.command != PaletteCommand::ToggleRail)
        );

        let zoomed_out = can_toggle_rail_for_viewport(1100.0, 80);
        assert!(zoomed_out);
        let items_out = filter_palette_commands("", zoomed_out);
        assert!(
            items_out
                .iter()
                .any(|i| i.command == PaletteCommand::ToggleRail)
        );
    }
}
