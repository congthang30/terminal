use ct_core::layout::{
    DEFAULT_MIN_PANE_WIDTH_PX, LayoutPreset, append_pane_ratio, apply_splitter_delta,
    clamp_single_split_ratio, remove_pane_ratio,
};
use ct_core::pty::PaneId;
use gpui::{Context, MouseMoveEvent, MouseUpEvent, Window};

use crate::views::terminal_group::TerminalPaneGroup;
use crate::views::terminal_view::{TermDrag, TerminalView};

impl TerminalView {
    pub fn add_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let inherited_cwd = self.active_live_cwd(cx);
        let tab = self.create_subtab(None, inherited_cwd, cx);
        let gid = self.next_group_id();
        self.focused_group_id = Some(gid.clone());
        self.is_zoomed = false;
        self.groups.push(TerminalPaneGroup {
            id: gid,
            active_tab_id: tab.id.clone(),
            tabs: vec![tab],
        });
        self.group_ratios = append_pane_ratio(&self.group_ratios);
        self.focus_active(window, cx);
        self.notify_changed();
        cx.notify();
    }

    pub fn add_tab_in_group(
        &mut self,
        group_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let inherited_cwd = self
            .groups
            .iter()
            .find(|g| g.id == group_id)
            .and_then(|g| g.active_tab())
            .map(|t| {
                t.terminal
                    .read(cx)
                    .current_cwd()
                    .unwrap_or_else(|| t.cwd.clone())
            })
            .or_else(|| Some(self.workspace_root.clone()));
        let tab = self.create_subtab(None, inherited_cwd, cx);
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) {
            group.active_tab_id = tab.id.clone();
            group.tabs.push(tab);
        }
        self.focused_group_id = Some(group_id.to_string());
        self.focus_active(window, cx);
        self.notify_changed();
        cx.notify();
    }

    pub fn select_tab(
        &mut self,
        group_id: &str,
        tab_id: &PaneId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) {
            group.active_tab_id = tab_id.clone();
        }
        self.focused_group_id = Some(group_id.to_string());
        self.focus_active(window, cx);
        self.notify_changed();
        cx.notify();
    }

    pub fn close_tab(
        &mut self,
        group_id: &str,
        tab_id: &PaneId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(group) = self.groups.iter_mut().find(|g| g.id == group_id) else {
            return;
        };
        if group.tabs.len() <= 1 {
            return;
        }
        if let Some(pos) = group.tabs.iter().position(|t| &t.id == tab_id) {
            let removed = group.tabs.remove(pos);
            removed.terminal.update(cx, |t, _| t.terminate_now());
            if &group.active_tab_id == tab_id {
                let next_idx = pos.min(group.tabs.len().saturating_sub(1));
                if let Some(next) = group.tabs.get(next_idx) {
                    group.active_tab_id = next.id.clone();
                }
            }
        }
        self.focus_active(window, cx);
        self.notify_changed();
        cx.notify();
    }

    pub fn close_group(&mut self, group_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.groups.len() <= 1 {
            if let Some(only) = self.groups.first().and_then(|g| g.active_tab()) {
                only.terminal.update(cx, |t, cx| t.restart(cx));
            }
            return;
        }
        if let Some(pos) = self.groups.iter().position(|g| g.id == group_id) {
            let removed = self.groups.remove(pos);
            for tab in removed.tabs {
                tab.terminal.update(cx, |t, _| t.terminate_now());
            }
            self.group_ratios = remove_pane_ratio(&self.group_ratios, pos);
            if self.focused_group_id.as_deref() == Some(group_id) {
                let next_idx = pos.min(self.groups.len().saturating_sub(1));
                self.focused_group_id = self.groups.get(next_idx).map(|g| g.id.clone());
            }
            if self.groups.len() <= 1 {
                self.is_zoomed = false;
            }
        }
        self.focus_active(window, cx);
        self.notify_changed();
        cx.notify();
    }

    pub fn close_focused_group(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(gid) = self.focused_group_id.clone() {
            self.close_group(&gid, window, cx);
        }
    }

    pub fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.groups.len() <= 1 {
            return;
        }
        self.is_zoomed = !self.is_zoomed;
        self.focus_active(window, cx);
        cx.notify();
    }

    pub fn set_layout_preset(
        &mut self,
        preset: LayoutPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.layout_preset = preset;
        self.is_zoomed = false;
        self.focus_active(window, cx);
        self.notify_changed();
        cx.notify();
    }

    pub fn active_live_cwd(&self, cx: &gpui::App) -> Option<String> {
        let gid = self.focused_group_id.as_deref()?;
        self.groups
            .iter()
            .find(|g| g.id == gid)
            .and_then(|g| g.active_tab())
            .map(|t| {
                t.terminal
                    .read(cx)
                    .current_cwd()
                    .unwrap_or_else(|| t.cwd.clone())
            })
            .or_else(|| Some(self.workspace_root.clone()))
    }

    pub(crate) fn begin_splitter_drag(&mut self, drag: TermDrag, start_x: f32) {
        self.active_drag = Some(match drag {
            TermDrag::ColumnSplitter { left_idx, .. } => {
                TermDrag::ColumnSplitter { left_idx, start_x }
            }
            TermDrag::MainStackSplitter { .. } => TermDrag::MainStackSplitter { start_x },
        });
    }

    pub(crate) fn on_splitter_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.active_drag else {
            return;
        };
        let cur_x = f32::from(event.position.x);
        let width = f32::from(window.viewport_size().width).max(300.0);
        match drag {
            TermDrag::ColumnSplitter { left_idx, start_x } => {
                self.group_ratios = apply_splitter_delta(
                    &self.group_ratios,
                    left_idx,
                    f64::from(cur_x - start_x),
                    f64::from(width),
                    DEFAULT_MIN_PANE_WIDTH_PX,
                );
                self.active_drag = Some(TermDrag::ColumnSplitter {
                    left_idx,
                    start_x: cur_x,
                });
            }
            TermDrag::MainStackSplitter { start_x } => {
                self.main_split_ratio = clamp_single_split_ratio(
                    self.main_split_ratio,
                    f64::from(cur_x - start_x),
                    f64::from(width),
                    DEFAULT_MIN_PANE_WIDTH_PX,
                );
                self.active_drag = Some(TermDrag::MainStackSplitter { start_x: cur_x });
            }
        }
        cx.notify();
    }

    pub(crate) fn on_splitter_up(
        &mut self,
        _: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.active_drag.take().is_some() {
            self.notify_changed();
            cx.notify();
        }
    }
}
