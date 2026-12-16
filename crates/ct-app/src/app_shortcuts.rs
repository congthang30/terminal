use ct_core::config::{load_workspace_session, save_session};
use ct_core::config_types::{SessionState, WorkspaceProfileConfig};
use ct_core::layout::{FocusDirection, LayoutPreset};
use ct_core::shortcuts::{KeyInput, ShortcutAction, match_global_shortcut};
use ct_core::views::agents::AgentCliPreset;
use gpui::{Context, KeyDownEvent, Window};

use crate::app::CtTerminalApp;
use crate::home_view::NewPaneSpec;
use crate::nav::{ActivePopover, NavTabId};
use crate::theme::{MAX_TERM_FONT_SIZE, MIN_TERM_FONT_SIZE};

impl CtTerminalApp {
    pub fn apply_layout_preset(
        &mut self,
        preset: LayoutPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_popover = ActivePopover::None;
        if self.active_tab == NavTabId::Terminal {
            self.terminal_view
                .update(cx, |t, cx| t.set_layout_preset(preset, window, cx));
        } else {
            self.active_tab = NavTabId::Home;
            self.home_view
                .update(cx, |home, cx| home.set_layout_preset(preset, window, cx));
        }
        cx.notify();
    }

    pub fn launch_agent_pane(
        &mut self,
        preset: &AgentCliPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_popover = ActivePopover::None;
        self.active_tab = NavTabId::Home;
        let spec = NewPaneSpec {
            title: if preset.command.is_empty() {
                String::new()
            } else {
                preset.name.clone()
            },
            icon: preset.icon.clone(),
            watermark: preset.watermark.clone(),
            cwd: Some(self.workspace_root.clone()),
            startup_cmd: (!preset.command.is_empty()).then(|| preset.command.clone()),
        };
        self.home_view
            .update(cx, |home, cx| home.add_pane(spec, window, cx));
        cx.notify();
    }

    pub fn switch_workspace(
        &mut self,
        workspace: WorkspaceProfileConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_popover = ActivePopover::None;
        // Persist outgoing workspace session before switching so it is never overwritten.
        self.save_session_now(cx);

        let target = load_workspace_session(&self.config, &workspace)
            .unwrap_or_else(|_| SessionState::for_workspace(&self.config, &workspace));
        self.profile_name = workspace.name;
        self.workspace_root = workspace.root_path.clone();
        if let Some(sz) = target.font_size {
            self.font_size = sz.clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE);
        }
        let next_font = self.font_size;
        let next_preset = LayoutPreset::parse(&target.layout_preset);

        self.home_view.update(cx, |home, cx| {
            home.set_workspace_root(workspace.root_path.clone());
            home.layout_preset = next_preset;
            home.main_split_ratio = target.main_split_ratio;
            home.hydrate_panes(target.panes, Some(target.focused_pane_id), cx);
            home.set_font_size(next_font, cx);
            home.focus_active(window, cx);
        });
        self.terminal_view.update(cx, |term, cx| {
            term.set_workspace_root(workspace.root_path.clone());
            term.hydrate_saved(target.terminal, cx);
            term.set_font_size(next_font, cx);
        });
        self.files_view.update(cx, |v, cx| {
            v.set_workspace_root(workspace.root_path.clone(), cx)
        });
        self.git_view.update(cx, |v, cx| {
            v.set_workspace_root(workspace.root_path.clone(), cx)
        });
        self.tasks_view.update(cx, |v, cx| {
            v.set_workspace_root(workspace.root_path.clone(), cx)
        });
        let rev_name = self.profile_name.clone();
        self.review_view.update(cx, |v, cx| {
            v.set_workspace(rev_name, workspace.root_path.clone(), target.review, cx)
        });
        if let Some(saved_theme) = target.theme.as_deref() {
            self.apply_theme(saved_theme, cx);
        }
        self.save_session_now(cx);
        cx.notify();
    }

    pub fn request_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.total_busy_panes(cx);
        if busy > 0 {
            self.close_confirm_busy = Some(busy);
            cx.notify();
            return;
        }
        self.force_quit(window, cx);
    }

    pub fn force_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_confirm_busy = None;
        self.save_session_now(cx);
        self.sysstats_handle.stop();
        self.home_view.update(cx, |home, cx| home.terminate_all(cx));
        self.terminal_view
            .update(cx, |term, cx| term.terminate_all(cx));
        window.remove_window();
        cx.quit();
    }

    pub fn total_busy_panes(&self, cx: &gpui::App) -> usize {
        self.home_view.read(cx).busy_pane_count(cx)
            + self.terminal_view.read(cx).busy_pane_count(cx)
    }

    pub(crate) fn adjust_font_size(&mut self, delta: i16, cx: &mut Context<Self>) {
        let next = (i32::from(self.font_size) + i32::from(delta))
            .clamp(i32::from(MIN_TERM_FONT_SIZE), i32::from(MAX_TERM_FONT_SIZE))
            as u16;
        if next == self.font_size {
            return;
        }
        self.font_size = next;
        self.home_view
            .update(cx, |home, cx| home.set_font_size(next, cx));
        self.terminal_view
            .update(cx, |term, cx| term.set_font_size(next, cx));
        self.mark_session_dirty();
        cx.notify();
    }

    pub(crate) fn drain_pending_font_delta(&mut self, cx: &mut Context<Self>) {
        let delta = self
            .pending_font_delta
            .lock()
            .map(|mut guard| std::mem::replace(&mut *guard, 0))
            .unwrap_or(0);
        if delta != 0 {
            self.adjust_font_size(i16::from(delta), cx);
        }
    }

    pub(crate) fn mark_session_dirty(&self) {
        if let Ok(mut guard) = self.session_dirty.lock() {
            *guard = true;
        }
    }

    pub(crate) fn flush_session_if_dirty(&self, cx: &gpui::App) {
        let is_dirty = self
            .session_dirty
            .lock()
            .map(|mut guard| std::mem::replace(&mut *guard, false))
            .unwrap_or(false);
        if is_dirty {
            self.save_session_now(cx);
        }
    }

    pub(crate) fn save_session_now(&self, cx: &gpui::App) {
        let home = self.home_view.read(cx);
        let term = self.terminal_view.read(cx).export_saved(cx);
        let session = SessionState {
            active_workspace: self.profile_name.clone(),
            workspace_root: self.workspace_root.clone(),
            layout_preset: home.layout_preset.as_str().to_string(),
            main_split_ratio: home.main_split_ratio,
            focused_pane_id: home
                .focused_pane_id
                .as_ref()
                .map(|p| p.as_str().to_string())
                .unwrap_or_default(),
            font_size: Some(self.font_size),
            theme: Some(self.theme_id.clone()),
            panes: home.saved_panes(cx),
            terminal: Some(term),
            review: Some(self.review_view.read(cx).export_marks()),
        };
        if let Err(err) = save_session(&session) {
            tracing::warn!(error = %err, "failed to save session");
        }
    }

    pub(crate) fn on_global_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        if self.close_confirm_busy.is_some() && ks.key == "escape" {
            self.close_confirm_busy = None;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let input = KeyInput {
            key: &ks.key,
            ctrl: ks.modifiers.control,
            shift: ks.modifiers.shift,
            alt: ks.modifiers.alt,
            meta: ks.modifiers.platform,
        };
        let Some(action) = match_global_shortcut(input, &self.config.shortcuts) else {
            return;
        };
        cx.stop_propagation();
        let on_term = self.active_tab == NavTabId::Terminal;
        match action {
            ShortcutAction::NewPane => self.handle_add_button(window, cx),
            ShortcutAction::ClosePane if on_term => self
                .terminal_view
                .update(cx, |t, cx| t.close_focused_group(window, cx)),
            ShortcutAction::ClosePane => self
                .home_view
                .update(cx, |h, cx| h.close_focused_pane(window, cx)),
            ShortcutAction::FocusPrevPane if on_term => self.terminal_view.update(cx, |t, cx| {
                t.focus_relative(FocusDirection::Prev, window, cx)
            }),
            ShortcutAction::FocusPrevPane => self.home_view.update(cx, |h, cx| {
                h.focus_relative(FocusDirection::Prev, window, cx)
            }),
            ShortcutAction::FocusNextPane if on_term => self.terminal_view.update(cx, |t, cx| {
                t.focus_relative(FocusDirection::Next, window, cx)
            }),
            ShortcutAction::FocusNextPane => self.home_view.update(cx, |h, cx| {
                h.focus_relative(FocusDirection::Next, window, cx)
            }),
            ShortcutAction::ZoomPane if on_term => self
                .terminal_view
                .update(cx, |t, cx| t.toggle_zoom(window, cx)),
            ShortcutAction::ZoomPane => {
                self.home_view.update(cx, |h, cx| h.toggle_zoom(window, cx))
            }
            ShortcutAction::ZoomIn => self.adjust_font_size(1, cx),
            ShortcutAction::ZoomOut => self.adjust_font_size(-1, cx),
            ShortcutAction::ZoomReset => {
                let target = self
                    .config
                    .font_size
                    .clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE);
                self.font_size = target;
                self.home_view
                    .update(cx, |h, cx| h.set_font_size(target, cx));
                self.terminal_view
                    .update(cx, |t, cx| t.set_font_size(target, cx));
                self.mark_session_dirty();
            }
            ShortcutAction::View1 => self.select_tab(NavTabId::Home, window, cx),
            ShortcutAction::View2 => self.select_tab(NavTabId::Files, window, cx),
            ShortcutAction::View3 => self.select_tab(NavTabId::Git, window, cx),
            ShortcutAction::View4 => self.select_tab(NavTabId::Terminal, window, cx),
            ShortcutAction::View5 => self.select_tab(NavTabId::Tasks, window, cx),
            ShortcutAction::View6 => self.select_tab(NavTabId::Docker, window, cx),
            ShortcutAction::View7 => self.select_tab(NavTabId::Ports, window, cx),
            ShortcutAction::View8 => self.select_tab(NavTabId::Review, window, cx),
            ShortcutAction::View9 => self.select_tab(NavTabId::Agents, window, cx),
            ShortcutAction::View0 => self.select_tab(NavTabId::Menu, window, cx),
            ShortcutAction::NextWaitingAgent => self.jump_to_next_waiting_agent(window, cx),
        }
        cx.notify();
    }
}
