use std::sync::{Arc, Mutex};
use std::time::Duration;

use ct_core::config_types::ShortcutsConfig;
use ct_core::layout::{
    FocusDirection, LayoutPreset, compute_layout_plan, cycle_focus_index, normalize_ratios,
};
use ct_core::pty::PaneId;
use ct_terminal_view::{TerminalLaunchConfig, TerminalPaneCallbacks, TerminalPaneView};
use gpui::{Context, FocusHandle, Focusable, MouseButton, Window, div, prelude::*, px};

use crate::home_view::StateChangedCallback;
use crate::theme::{
    DEFAULT_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE, MIN_TERM_FONT_SIZE, RADIUS_PANEL, ThemeTokens,
};
use crate::views::terminal_group::{TerminalPaneGroup, TerminalSubTab};
use crate::views::terminal_layout::render_terminal_layout_body;

const TITLE_DRAIN_TICK: Duration = Duration::from_millis(200);

#[derive(Clone, Copy)]
pub(crate) enum TermDrag {
    ColumnSplitter { left_idx: usize, start_x: f32 },
    MainStackSplitter { start_x: f32 },
}

pub struct TerminalView {
    pub groups: Vec<TerminalPaneGroup>,
    pub group_ratios: Vec<f64>,
    pub layout_preset: LayoutPreset,
    pub main_split_ratio: f64,
    pub focused_group_id: Option<String>,
    pub is_zoomed: bool,
    pub font_size: u16,
    pub workspace_root: String,
    shortcuts: ShortcutsConfig,
    pub(crate) theme: ThemeTokens,
    next_seq: u64,
    pub(crate) active_drag: Option<TermDrag>,
    pending_titles: Arc<Mutex<Vec<(PaneId, String)>>>,
    on_state_changed: Option<StateChangedCallback>,
    on_font_delta: Option<Arc<dyn Fn(i8) + Send + Sync>>,
}

impl TerminalView {
    #[allow(
        clippy::too_many_arguments,
        reason = "initial wiring from CtTerminalApp"
    )]
    pub fn new(
        font_size: u16,
        workspace_root: String,
        shortcuts: ShortcutsConfig,
        theme: ThemeTokens,
        on_state_changed: Option<StateChangedCallback>,
        on_font_delta: Option<Arc<dyn Fn(i8) + Send + Sync>>,
        cx: &mut Context<Self>,
    ) -> Self {
        let pending_titles = Arc::new(Mutex::new(Vec::new()));
        let mut view = Self {
            groups: Vec::new(),
            group_ratios: Vec::new(),
            layout_preset: LayoutPreset::Columns,
            main_split_ratio: 60.0,
            focused_group_id: None,
            is_zoomed: false,
            font_size: font_size.clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE),
            workspace_root,
            shortcuts,
            theme,
            next_seq: 1,
            active_drag: None,
            pending_titles,
            on_state_changed,
            on_font_delta,
        };
        view.spawn_initial_group(cx);

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TITLE_DRAIN_TICK).await;
                let keep_going = this.update(cx, |v, cx| {
                    if v.drain_pending_titles() {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();
        view
    }

    pub(crate) fn spawn_initial_group(&mut self, cx: &mut Context<Self>) {
        let cwd = self.workspace_root.clone();
        let tab = self.create_subtab(None, Some(cwd), cx);
        let gid = self.next_group_id();
        self.focused_group_id = Some(gid.clone());
        self.groups.push(TerminalPaneGroup {
            id: gid,
            active_tab_id: tab.id.clone(),
            tabs: vec![tab],
        });
        self.group_ratios = normalize_ratios(&[100.0]);
    }

    pub(crate) fn next_group_id(&mut self) -> String {
        let n = self.next_seq;
        self.next_seq += 1;
        format!("tgroup-{n}")
    }

    pub(crate) fn next_tab_id(&mut self) -> PaneId {
        let n = self.next_seq;
        self.next_seq += 1;
        PaneId::generated("term-tab", n)
    }

    pub(crate) fn create_subtab(
        &mut self,
        title: Option<String>,
        cwd: Option<String>,
        cx: &mut Context<Self>,
    ) -> TerminalSubTab {
        let id = self.next_tab_id();
        let tab_num = self.next_seq.saturating_sub(1);
        let label = title.unwrap_or_else(|| format!("Shell {tab_num}"));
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

    fn drain_pending_titles(&mut self) -> bool {
        let updates = self
            .pending_titles
            .lock()
            .map(|mut g| std::mem::take(&mut *g))
            .unwrap_or_default();
        let mut changed = false;
        for (pid, title) in updates {
            let trimmed = title.trim();
            if trimmed.is_empty() {
                continue;
            }
            for group in &mut self.groups {
                if let Some(tab) = group.tabs.iter_mut().find(|t| t.id == pid)
                    && tab.title != trimmed
                {
                    tab.title = trimmed.to_string();
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn focus_group(&mut self, group_id: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.focused_group_id = Some(group_id.to_string());
        self.focus_active(window, cx);
        self.notify_changed();
        cx.notify();
    }

    pub fn focus_relative(
        &mut self,
        dir: FocusDirection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cur = self
            .focused_group_id
            .as_deref()
            .and_then(|id| self.groups.iter().position(|g| g.id == id));
        if let Some(next_idx) = cycle_focus_index(cur, self.groups.len(), dir)
            && let Some(gid) = self.groups.get(next_idx).map(|g| g.id.clone())
        {
            self.focus_group(&gid, window, cx);
        }
    }

    pub fn set_font_size(&mut self, font_size: u16, cx: &mut Context<Self>) {
        self.font_size = font_size.clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE);
        let px = f32::from(self.font_size);
        for tab in self.groups.iter().flat_map(|g| &g.tabs) {
            tab.terminal.update(cx, |t, cx| t.set_font_size(px, cx));
        }
        cx.notify();
    }

    pub fn reset_font_size(&mut self, cx: &mut Context<Self>) {
        self.set_font_size(DEFAULT_TERM_FONT_SIZE, cx);
    }

    pub fn set_workspace_root(&mut self, root: String) {
        self.workspace_root = root;
    }

    pub fn active_focus_handle(&self, cx: &gpui::App) -> Option<FocusHandle> {
        let gid = self.focused_group_id.as_deref()?;
        self.groups
            .iter()
            .find(|g| g.id == gid)
            .and_then(|g| g.active_tab())
            .map(|t| t.terminal.read(cx).focus_handle(cx))
    }

    pub fn focus_active(&self, window: &mut Window, cx: &mut gpui::App) {
        if let Some(handle) = self.active_focus_handle(cx) {
            handle.focus(window, cx);
        }
    }

    pub fn busy_pane_count(&self, cx: &gpui::App) -> usize {
        self.groups
            .iter()
            .flat_map(|g| &g.tabs)
            .filter(|t| t.terminal.read(cx).has_foreground_job())
            .count()
    }

    pub fn has_error(&self, cx: &gpui::App) -> bool {
        self.groups
            .iter()
            .flat_map(|g| &g.tabs)
            .any(|t| t.terminal.read(cx).has_error())
    }

    pub fn terminate_all(&mut self, cx: &mut Context<Self>) {
        for tab in self.groups.iter().flat_map(|g| &g.tabs) {
            tab.terminal.update(cx, |t, _| t.terminate_now());
        }
    }

    pub(crate) fn notify_changed(&self) {
        if let Some(cb) = &self.on_state_changed {
            cb();
        }
    }
}

impl Render for TerminalView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused_idx = self
            .focused_group_id
            .as_deref()
            .and_then(|id| self.groups.iter().position(|g| g.id == id))
            .unwrap_or(0);
        let plan = compute_layout_plan(
            self.layout_preset,
            self.groups.len(),
            focused_idx,
            &self.group_ratios,
            self.main_split_ratio,
            self.is_zoomed,
        );

        div()
            .id("terminal-view-root")
            .flex()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS_PANEL))
            .overflow_hidden()
            .on_mouse_move(cx.listener(Self::on_splitter_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_splitter_up))
            .child(render_terminal_layout_body(self, &plan, cx))
    }
}
