use std::sync::Arc;

use ct_core::config_types::{SavedPaneState, ShortcutsConfig};
use ct_core::layout::{
    FocusDirection, LayoutPreset, compute_layout_plan, cycle_focus_index, normalize_ratios,
};
use ct_core::pty::PaneId;
use ct_terminal_view::{TerminalLaunchConfig, TerminalPaneCallbacks, TerminalPaneView};
use gpui::{Context, Entity, FocusHandle, Focusable, MouseButton, Window, div, prelude::*, px};

use crate::home_layout::render_home_layout_body;
use crate::pane_tile::{HomePaneRecord, PaneTileRenderArgs, render_home_pane_tile};
use crate::theme::{
    DEFAULT_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE, MIN_TERM_FONT_SIZE, RADIUS_PANEL, ThemeTokens,
};

#[derive(Clone)]
pub struct NewPaneSpec {
    pub title: String,
    pub icon: String,
    pub watermark: String,
    pub cwd: Option<String>,
    pub startup_cmd: Option<String>,
}

#[derive(Clone, Copy)]
pub(crate) enum ActiveDrag {
    ColumnSplitter { left_idx: usize, start_x: f32 },
    MainStackSplitter { start_x: f32 },
}

pub type StateChangedCallback = Arc<dyn Fn() + Send + Sync>;

pub struct HomeView {
    pub panes: Vec<HomePaneRecord>,
    pub pane_ratios: Vec<f64>,
    pub layout_preset: LayoutPreset,
    pub main_split_ratio: f64,
    pub focused_pane_id: Option<PaneId>,
    pub is_zoomed: bool,
    pub font_size: u16,
    pub workspace_root: String,
    shortcuts: ShortcutsConfig,
    pub(crate) theme: ThemeTokens,
    next_seq: u64,
    pub(crate) picker_pane_id: Option<PaneId>,
    pub(crate) rename_state: Option<(PaneId, String)>,
    pub(crate) rename_focus: FocusHandle,
    pub(crate) active_drag: Option<ActiveDrag>,
    on_state_changed: Option<StateChangedCallback>,
    on_font_delta: Option<Arc<dyn Fn(i8) + Send + Sync>>,
}

impl HomeView {
    #[allow(
        clippy::too_many_arguments,
        reason = "initial hydration parameters from persisted session"
    )]
    pub fn new(
        initial_panes: Vec<SavedPaneState>,
        preset: LayoutPreset,
        main_split_ratio: f64,
        focused_id: Option<String>,
        font_size: u16,
        workspace_root: String,
        shortcuts: ShortcutsConfig,
        theme: ThemeTokens,
        on_state_changed: Option<StateChangedCallback>,
        on_font_delta: Option<Arc<dyn Fn(i8) + Send + Sync>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            panes: Vec::new(),
            pane_ratios: Vec::new(),
            layout_preset: preset,
            main_split_ratio,
            focused_pane_id: None,
            is_zoomed: false,
            font_size: font_size.clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE),
            workspace_root,
            shortcuts,
            theme,
            next_seq: 1,
            picker_pane_id: None,
            rename_state: None,
            rename_focus: cx.focus_handle(),
            active_drag: None,
            on_state_changed,
            on_font_delta,
        };
        view.hydrate_panes(initial_panes, focused_id, cx);
        view
    }

    pub fn close_focused_pane(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(pid) = self.focused_pane_id.clone() {
            self.close_pane_by_id(&pid, window, cx);
        }
    }

    pub fn focus_pane_by_id(&mut self, pid: &PaneId, window: &mut Window, cx: &mut Context<Self>) {
        self.focused_pane_id = Some(pid.clone());
        self.picker_pane_id = None;
        self.focus_active(window, cx);
        self.notify_state_changed();
        cx.notify();
    }

    pub fn active_focus_handle(&self, cx: &gpui::App) -> Option<FocusHandle> {
        let pid = self.focused_pane_id.as_ref()?;
        self.panes
            .iter()
            .find(|p| &p.id == pid)
            .map(|rec| rec.terminal.read(cx).focus_handle(cx))
    }

    pub fn focus_active(&self, window: &mut Window, cx: &mut gpui::App) {
        if let Some(handle) = self.active_focus_handle(cx) {
            handle.focus(window, cx);
        }
    }

    pub fn focus_relative(
        &mut self,
        dir: FocusDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self
            .focused_pane_id
            .as_ref()
            .and_then(|id| self.panes.iter().position(|p| &p.id == id));
        if let Some(next_idx) = cycle_focus_index(cur, self.panes.len(), dir)
            && let Some(target) = self.panes.get(next_idx).map(|p| p.id.clone())
        {
            self.focus_pane_by_id(&target, window, cx);
        }
    }

    pub fn toggle_zoom(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_zoomed = !self.is_zoomed;
        self.focus_active(window, cx);
        self.notify_state_changed();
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
        self.notify_state_changed();
        cx.notify();
    }

    pub fn set_font_size(&mut self, next_size: u16, cx: &mut Context<Self>) {
        let clamped = next_size.clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE);
        self.font_size = clamped;
        for pane in &self.panes {
            pane.terminal
                .update(cx, |term, cx| term.set_font_size(f32::from(clamped), cx));
        }
        cx.notify();
    }

    pub fn reset_font_size(&mut self, cx: &mut Context<Self>) {
        self.set_font_size(DEFAULT_TERM_FONT_SIZE, cx);
    }

    pub fn set_workspace_root(&mut self, next_root: String) {
        self.workspace_root = next_root;
    }

    pub fn busy_pane_count(&self, cx: &gpui::App) -> usize {
        self.panes
            .iter()
            .filter(|p| p.terminal.read(cx).has_foreground_job())
            .count()
    }

    pub fn has_error(&self, cx: &gpui::App) -> bool {
        self.panes.iter().any(|p| p.terminal.read(cx).has_error())
    }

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

    pub(crate) fn render_tile_at(&self, idx: usize, cx: &mut Context<Self>) -> gpui::AnyElement {
        let Some(rec) = self.panes.get(idx) else {
            return div().into_any_element();
        };
        let rename_draft = self
            .rename_state
            .as_ref()
            .and_then(|(pid, draft)| (*pid == rec.id).then_some(draft.as_str()));
        render_home_pane_tile(
            PaneTileRenderArgs {
                record: rec,
                is_focused: self.focused_pane_id.as_ref() == Some(&rec.id),
                is_single_pane: self.panes.len() <= 1,
                is_picker_open: self.picker_pane_id.as_ref() == Some(&rec.id),
                rename_draft,
                theme: &self.theme,
            },
            cx,
        )
        .into_any_element()
    }

    pub(crate) fn notify_state_changed(&self) {
        if let Some(cb) = &self.on_state_changed {
            cb();
        }
    }

    pub(crate) fn allocate_pane_id(&mut self) -> PaneId {
        let id = PaneId::generated("pane", self.next_seq);
        self.next_seq += 1;
        id
    }

    pub(crate) fn bump_seq_past(&mut self, pid: &PaneId) {
        if let Some(num) = pid
            .as_str()
            .strip_prefix("pane-")
            .and_then(|s| s.parse::<u64>().ok())
        {
            self.next_seq = self.next_seq.max(num + 1);
        }
    }

    pub(crate) fn spawn_terminal(
        &self,
        pane_id: PaneId,
        cwd: Option<String>,
        startup_cmd: Option<String>,
        cx: &mut Context<Self>,
    ) -> Entity<TerminalPaneView> {
        let launch = TerminalLaunchConfig {
            pane_id,
            cwd,
            shell: None,
            startup_cmd,
        };
        let callbacks = TerminalPaneCallbacks {
            on_font_delta: self.on_font_delta.clone(),
            ..TerminalPaneCallbacks::default()
        };
        let palette = self.theme.to_terminal_palette();
        let shortcuts = self.shortcuts.clone();
        let font_size = f32::from(self.font_size);
        cx.new(|cx| TerminalPaneView::new(launch, font_size, palette, shortcuts, callbacks, cx))
    }
}

impl Render for HomeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused_idx = self
            .focused_pane_id
            .as_ref()
            .and_then(|id| self.panes.iter().position(|p| &p.id == id))
            .unwrap_or(0);
        let plan = compute_layout_plan(
            self.layout_preset,
            self.panes.len(),
            focused_idx,
            &self.pane_ratios,
            self.main_split_ratio,
            self.is_zoomed,
        );
        div()
            .id("home-view-container")
            .flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS_PANEL))
            .border_1()
            .border_color(self.theme.border_cyan)
            .bg(self.theme.bg_window)
            .overflow_hidden()
            .on_mouse_move(cx.listener(Self::on_splitter_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_splitter_up))
            .child(render_home_layout_body(self, &plan, cx))
    }
}
