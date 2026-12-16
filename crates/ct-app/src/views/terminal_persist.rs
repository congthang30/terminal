use std::sync::Arc;

use ct_core::config_types::{
    SavedTerminalGroupState, SavedTerminalTabState, SavedTerminalViewState,
};
use ct_core::layout::{LayoutPreset, normalize_ratios};
use ct_core::pty::PaneId;
use ct_terminal_view::{TerminalLaunchConfig, TerminalPaneCallbacks, TerminalPaneView};
use gpui::{Context, prelude::*};

use crate::views::terminal_group::{TerminalPaneGroup, TerminalSubTab};
use crate::views::terminal_view::TerminalView;

impl TerminalView {
    pub(crate) fn create_subtab(
        &mut self,
        title: Option<String>,
        cwd: Option<String>,
        cx: &mut Context<Self>,
    ) -> TerminalSubTab {
        let id = self.next_tab_id();
        self.create_subtab_with_id(id, title, cwd, cx)
    }

    pub(crate) fn create_subtab_with_id(
        &mut self,
        id: PaneId,
        title: Option<String>,
        cwd: Option<String>,
        cx: &mut Context<Self>,
    ) -> TerminalSubTab {
        if let Some(n) = id
            .as_str()
            .strip_prefix("term-tab-")
            .and_then(|s| s.parse::<u64>().ok())
        {
            self.next_seq = self.next_seq.max(n + 1);
        }
        let label = title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| format!("Shell {}", self.next_seq.saturating_sub(1)));
        let resolved_cwd = cwd.unwrap_or_else(|| self.workspace_root.clone());
        let launch = TerminalLaunchConfig {
            pane_id: id.clone(),
            shell: None,
            cwd: Some(resolved_cwd.clone()),
            startup_cmd: None,
        };
        let titles_sink = Arc::clone(&self.pending_titles);
        let callbacks = TerminalPaneCallbacks {
            on_title: Some(Arc::new(move |pid, new_title| {
                if let Ok(mut guard) = titles_sink.lock() {
                    guard.push((pid.clone(), new_title));
                }
            })),
            on_font_delta: self.on_font_delta.clone(),
            ..Default::default()
        };
        let (palette, font_size, shortcuts) = (
            self.theme.to_terminal_palette(),
            f32::from(self.font_size),
            self.shortcuts.clone(),
        );
        let terminal = cx
            .new(|cx| TerminalPaneView::new(launch, font_size, palette, shortcuts, callbacks, cx));
        TerminalSubTab {
            id,
            title: label,
            cwd: resolved_cwd,
            terminal,
        }
    }

    pub fn hydrate_saved(&mut self, saved: Option<SavedTerminalViewState>, cx: &mut Context<Self>) {
        self.terminate_all(cx);
        self.groups.clear();
        self.group_ratios.clear();
        self.is_zoomed = false;

        let Some(state) = saved.filter(|s| !s.groups.is_empty()) else {
            self.layout_preset = LayoutPreset::Columns;
            self.main_split_ratio = 60.0;
            self.spawn_initial_group(cx);
            cx.notify();
            return;
        };

        self.layout_preset = LayoutPreset::parse(&state.layout_preset);
        self.main_split_ratio = state.main_split_ratio.clamp(25.0, 80.0);
        let mut ratios = Vec::with_capacity(state.groups.len());

        for g in state.groups {
            let mut tabs = Vec::new();
            for t in g.tabs {
                let id = PaneId::parse(t.id).unwrap_or_else(|_| self.next_tab_id());
                let cwd = if t.cwd.trim().is_empty() {
                    self.workspace_root.clone()
                } else {
                    t.cwd
                };
                tabs.push(self.create_subtab_with_id(id, Some(t.title), Some(cwd), cx));
            }
            if tabs.is_empty() {
                let fallback_cwd = self.workspace_root.clone();
                tabs.push(self.create_subtab(None, Some(fallback_cwd), cx));
            }
            let active_tab_id = tabs
                .iter()
                .find(|t| t.id.as_str() == g.active_tab_id)
                .or_else(|| tabs.first())
                .map(|t| t.id.clone())
                .unwrap_or_else(|| self.next_tab_id());
            let gid = if g.id.trim().is_empty() {
                self.next_group_id()
            } else {
                g.id
            };
            self.groups.push(TerminalPaneGroup {
                id: gid,
                active_tab_id,
                tabs,
            });
            ratios.push(g.ratio);
        }

        self.group_ratios = normalize_ratios(&ratios);
        self.focused_group_id = self
            .groups
            .iter()
            .find(|g| g.id == state.focused_group_id)
            .or_else(|| self.groups.first())
            .map(|g| g.id.clone());
        cx.notify();
    }

    pub fn export_saved(&self, cx: &gpui::App) -> SavedTerminalViewState {
        let ratios = normalize_ratios(&self.group_ratios);
        let groups = self
            .groups
            .iter()
            .enumerate()
            .map(|(idx, g)| SavedTerminalGroupState {
                id: g.id.clone(),
                active_tab_id: g.active_tab_id.as_str().to_string(),
                ratio: ratios.get(idx).copied().unwrap_or(100.0),
                tabs: g
                    .tabs
                    .iter()
                    .map(|t| SavedTerminalTabState {
                        id: t.id.as_str().to_string(),
                        title: t.title.clone(),
                        cwd: t
                            .terminal
                            .read(cx)
                            .current_cwd()
                            .unwrap_or_else(|| t.cwd.clone()),
                    })
                    .collect(),
            })
            .collect();
        SavedTerminalViewState {
            layout_preset: self.layout_preset.as_str().to_string(),
            main_split_ratio: self.main_split_ratio,
            focused_group_id: self.focused_group_id.clone().unwrap_or_default(),
            groups,
        }
    }
}
