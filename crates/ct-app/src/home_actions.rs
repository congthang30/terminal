use ct_core::config_types::SavedPaneState;
use ct_core::layout::{
    DEFAULT_MIN_PANE_WIDTH_PX, append_pane_ratio, apply_splitter_delta, clamp_single_split_ratio,
    normalize_ratios, remove_pane_ratio,
};
use ct_core::pty::PaneId;
use gpui::{Context, Focusable, KeyDownEvent, MouseMoveEvent, MouseUpEvent, Window};

use crate::home_view::{ActiveDrag, HomeView, NewPaneSpec};
use crate::pane_tile::HomePaneRecord;

impl HomeView {
    pub fn saved_panes(&self, cx: &gpui::App) -> Vec<SavedPaneState> {
        let ratios = normalize_ratios(&self.pane_ratios);
        self.panes
            .iter()
            .enumerate()
            .map(|(idx, p)| p.to_saved(ratios.get(idx).copied().unwrap_or(100.0), cx))
            .collect()
    }

    pub fn terminate_all(&mut self, cx: &mut Context<Self>) {
        for pane in self.panes.drain(..) {
            pane.terminal.update(cx, |term, _| term.terminate_now());
        }
        self.pane_ratios.clear();
    }

    pub fn hydrate_panes(
        &mut self,
        saved: Vec<SavedPaneState>,
        focused_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        self.terminate_all(cx);
        let mut ratios = Vec::with_capacity(saved.len());
        for item in saved {
            let pid = PaneId::parse(item.id.clone()).unwrap_or_else(|_| self.allocate_pane_id());
            self.bump_seq_past(&pid);
            let term = self.spawn_terminal(
                pid.clone(),
                Some(item.cwd.clone()),
                item.startup_cmd.clone(),
                cx,
            );
            self.panes.push(HomePaneRecord {
                id: pid,
                title: item.title,
                icon: item.icon,
                watermark: item.watermark,
                cwd: item.cwd,
                startup_cmd: item.startup_cmd,
                terminal: term,
            });
            ratios.push(item.ratio);
        }
        self.pane_ratios = normalize_ratios(&ratios);
        self.focused_pane_id = focused_id
            .and_then(|id| {
                self.panes
                    .iter()
                    .find(|p| p.id.as_str() == id)
                    .map(|p| p.id.clone())
            })
            .or_else(|| self.panes.first().map(|p| p.id.clone()));
        self.is_zoomed = false;
        self.picker_pane_id = None;
        self.rename_state = None;
        cx.notify();
    }

    pub fn add_pane(&mut self, spec: NewPaneSpec, window: &mut Window, cx: &mut Context<Self>) {
        let pid = self.allocate_pane_id();
        let cwd = spec.cwd.unwrap_or_else(|| self.workspace_root.clone());
        let term =
            self.spawn_terminal(pid.clone(), Some(cwd.clone()), spec.startup_cmd.clone(), cx);
        let focus_handle = term.read(cx).focus_handle(cx);
        self.panes.push(HomePaneRecord {
            id: pid.clone(),
            title: spec.title,
            icon: spec.icon,
            watermark: spec.watermark,
            cwd,
            startup_cmd: spec.startup_cmd,
            terminal: term,
        });
        self.pane_ratios = append_pane_ratio(&self.pane_ratios);
        self.is_zoomed = false;
        self.focused_pane_id = Some(pid);
        focus_handle.focus(window, cx);
        self.notify_state_changed();
        cx.notify();
    }

    pub fn close_focused_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pid) = self.focused_pane_id.clone() {
            self.close_pane_by_id(&pid, window, cx);
        }
    }

    pub fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.is_empty() {
            return;
        }
        self.is_zoomed = !self.is_zoomed;
        self.focus_active(window, cx);
        self.notify_state_changed();
        cx.notify();
    }

    pub fn close_pane_by_id(&mut self, pid: &PaneId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(idx) = self.panes.iter().position(|p| &p.id == pid) else {
            return;
        };
        let removed = self.panes.remove(idx);
        removed.terminal.update(cx, |term, _| term.terminate_now());
        self.pane_ratios = remove_pane_ratio(&self.pane_ratios, idx);
        if self.rename_state.as_ref().is_some_and(|(id, _)| id == pid) {
            self.rename_state = None;
        }
        if self.focused_pane_id.as_ref() == Some(pid) {
            self.focused_pane_id = if self.panes.is_empty() {
                None
            } else {
                let next_idx = idx.min(self.panes.len().saturating_sub(1));
                self.panes.get(next_idx).map(|p| p.id.clone())
            };
        }
        self.is_zoomed = false;
        self.picker_pane_id = None;
        self.focus_active(window, cx);
        self.notify_state_changed();
        cx.notify();
    }

    pub(crate) fn toggle_icon_picker(&mut self, pid: &PaneId, cx: &mut Context<Self>) {
        self.picker_pane_id = if self.picker_pane_id.as_ref() == Some(pid) {
            None
        } else {
            Some(pid.clone())
        };
        cx.notify();
    }

    pub(crate) fn set_pane_icon(
        &mut self,
        pid: &PaneId,
        icon: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pane) = self.panes.iter_mut().find(|p| &p.id == pid) {
            pane.icon = icon;
        }
        self.picker_pane_id = None;
        self.focus_active(window, cx);
        self.notify_state_changed();
        cx.notify();
    }

    pub(crate) fn set_pane_watermark(
        &mut self,
        pid: &PaneId,
        watermark: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pane) = self.panes.iter_mut().find(|p| &p.id == pid) {
            pane.watermark = watermark;
        }
        self.picker_pane_id = None;
        self.focus_active(window, cx);
        self.notify_state_changed();
        cx.notify();
    }

    pub(crate) fn begin_rename(
        &mut self,
        pid: &PaneId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(pane) = self.panes.iter().find(|p| &p.id == pid) {
            self.rename_state = Some((pid.clone(), pane.title.clone()));
            self.rename_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub(crate) fn handle_rename_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((pid, mut draft)) = self.rename_state.take() else {
            return;
        };
        match event.keystroke.key.as_str() {
            "enter" => {
                if let Some(pane) = self.panes.iter_mut().find(|p| p.id == pid) {
                    pane.title = draft.trim().to_string();
                }
                self.focus_active(window, cx);
                self.notify_state_changed();
            }
            "escape" => self.focus_active(window, cx),
            "backspace" => {
                draft.pop();
                self.rename_state = Some((pid, draft));
            }
            _ => {
                if let Some(ch) = &event.keystroke.key_char
                    && draft.chars().count() < 40
                {
                    draft.push_str(ch);
                }
                self.rename_state = Some((pid, draft));
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    pub(crate) fn begin_splitter_drag(&mut self, drag: ActiveDrag, start_x: f32) {
        self.active_drag = Some(match drag {
            ActiveDrag::ColumnSplitter { left_idx, .. } => {
                ActiveDrag::ColumnSplitter { left_idx, start_x }
            }
            ActiveDrag::MainStackSplitter { .. } => ActiveDrag::MainStackSplitter { start_x },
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
        let container_w = f32::from(window.viewport_size().width).max(300.0);
        match drag {
            ActiveDrag::ColumnSplitter { left_idx, start_x } => {
                self.pane_ratios = apply_splitter_delta(
                    &self.pane_ratios,
                    left_idx,
                    f64::from(cur_x - start_x),
                    f64::from(container_w),
                    DEFAULT_MIN_PANE_WIDTH_PX,
                );
                self.active_drag = Some(ActiveDrag::ColumnSplitter {
                    left_idx,
                    start_x: cur_x,
                });
            }
            ActiveDrag::MainStackSplitter { start_x } => {
                self.main_split_ratio = clamp_single_split_ratio(
                    self.main_split_ratio,
                    f64::from(cur_x - start_x),
                    f64::from(container_w),
                    DEFAULT_MIN_PANE_WIDTH_PX,
                );
                self.active_drag = Some(ActiveDrag::MainStackSplitter { start_x: cur_x });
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
            self.notify_state_changed();
            cx.notify();
        }
    }

    pub fn set_shortcuts(
        &mut self,
        shortcuts: ct_core::config_types::ShortcutsConfig,
        cx: &mut Context<Self>,
    ) {
        self.shortcuts = shortcuts.clone();
        for pane in &self.panes {
            pane.terminal
                .update(cx, |term, _| term.set_shortcuts(shortcuts.clone()));
        }
    }
}
