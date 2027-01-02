use ct_core::config::workspace_session_slug;
use ct_core::config_types::WorkspaceProfileConfig;
use ct_core::layout::{FocusDirection, LayoutPreset};
use ct_core::shortcuts::{KeyInput, ShortcutAction, match_global_shortcut};
use gpui::{Context, KeyDownEvent, Window};

use crate::app::CtTerminalApp;
use crate::app_workspaces::WorkspaceRuntime;
use crate::nav::{ActivePopover, NavTabId};
use crate::theme::{MAX_TERM_FONT_SIZE, MIN_TERM_FONT_SIZE, clamp_ui_scale, step_ui_scale};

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
            self.select_tab(NavTabId::Home, window, cx);
            self.home_view
                .update(cx, |home, cx| home.set_layout_preset(preset, window, cx));
        }
        cx.notify();
    }

    pub fn request_close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.total_busy_panes(cx);
        if busy > 0 {
            let modal = crate::modal_keys::ActiveModal::CloseWindow { busy_count: busy };
            self.open_modal(modal, Some(window), cx);
            return;
        }
        self.try_save_and_quit(window, cx);
    }

    pub fn force_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.try_save_and_quit(window, cx);
    }

    pub fn try_save_and_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let existing = match self.active_modal.as_ref() {
            Some(crate::modal_keys::ActiveModal::UnsavedQuit { backup_errors, .. }) => {
                backup_errors.clone()
            }
            _ => Vec::new(),
        };
        self.try_save_and_quit_with_backup_errors(existing, window, cx);
    }

    pub(crate) fn try_save_and_quit_with_backup_errors(
        &mut self,
        backup_errors: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let report = self.save_all_sessions_now(cx);
        let backup_errors = crate::modal_keys::retain_unresolved_backup_errors(
            backup_errors,
            &report.recovery_dirty_slugs,
        );
        if !report.is_clean() || !backup_errors.is_empty() {
            self.open_modal(
                crate::modal_keys::ActiveModal::UnsavedQuit {
                    write_failed: report.write_failed,
                    recovery_dirty: report.recovery_dirty,
                    recovery_dirty_slugs: report.recovery_dirty_slugs,
                    backup_errors,
                },
                Some(window),
                cx,
            );
            return;
        }
        self.quit_without_saving(window, cx);
    }

    pub fn quit_without_saving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active_modal = None;
        self.shared_runtime.unregister_all_managed_panes();
        self.shared_runtime.shutdown();
        self.sysstats_handle.stop();
        self.home_view.update(cx, |home, cx| home.terminate_all(cx));
        self.terminal_view
            .update(cx, |term, cx| term.terminate_all(cx));
        self.terminate_cached_workspaces(cx);
        window.remove_window();
        cx.quit();
    }

    pub fn total_busy_panes(&self, cx: &gpui::App) -> usize {
        self.home_view.read(cx).busy_pane_count(cx)
            + self.terminal_view.read(cx).busy_pane_count(cx)
            + self.cached_busy_panes(cx)
    }

    pub(crate) fn cached_busy_panes(&self, cx: &gpui::App) -> usize {
        self.cached_workspaces
            .values()
            .map(|w| {
                w.home_view.read(cx).busy_pane_count(cx)
                    + w.terminal_view.read(cx).busy_pane_count(cx)
            })
            .sum()
    }

    pub fn is_workspace_cached(&self, workspace: &WorkspaceProfileConfig) -> bool {
        let key = workspace_session_slug(&workspace.name, &workspace.root_path);
        self.cached_workspaces.contains_key(&key)
    }

    pub(crate) fn refresh_cached_workspace_config(
        &self,
        cached: &WorkspaceRuntime,
        cx: &mut Context<Self>,
    ) {
        let (sc, ws_list) = (
            self.config.shortcuts.clone(),
            self.config.workspaces.clone(),
        );
        cached
            .home_view
            .update(cx, |h, cx| h.set_shortcuts(sc.clone(), cx));
        cached
            .terminal_view
            .update(cx, |t, cx| t.set_shortcuts(sc, cx));
        cached
            .review_view
            .update(cx, |r, cx| r.set_workspaces(ws_list, cx));
    }

    pub(crate) fn swap_active_workspace(&mut self, incoming: WorkspaceRuntime) -> WorkspaceRuntime {
        WorkspaceRuntime {
            profile_name: std::mem::replace(&mut self.profile_name, incoming.profile_name),
            workspace_root: std::mem::replace(&mut self.workspace_root, incoming.workspace_root),
            theme_id: std::mem::replace(&mut self.theme_id, incoming.theme_id),
            font_size: std::mem::replace(&mut self.font_size, incoming.font_size),
            home_view: std::mem::replace(&mut self.home_view, incoming.home_view),
            terminal_view: std::mem::replace(&mut self.terminal_view, incoming.terminal_view),
            files_view: std::mem::replace(&mut self.files_view, incoming.files_view),
            git_view: std::mem::replace(&mut self.git_view, incoming.git_view),
            tasks_view: std::mem::replace(&mut self.tasks_view, incoming.tasks_view),
            review_view: std::mem::replace(&mut self.review_view, incoming.review_view),
            shared_context: std::mem::replace(
                &mut self.shared_context_state,
                incoming.shared_context,
            ),
            session_dirty: std::mem::replace(&mut self.session_dirty, incoming.session_dirty),
            session_save_retry: std::mem::replace(
                &mut self.session_save_retry,
                incoming.session_save_retry,
            ),
        }
    }

    pub(crate) fn adjust_font_size(&mut self, delta: i16, cx: &mut Context<Self>) {
        let next = (i32::from(self.font_size) + i32::from(delta))
            .clamp(i32::from(MIN_TERM_FONT_SIZE), i32::from(MAX_TERM_FONT_SIZE))
            as u16;
        let next_scale = step_ui_scale(self.ui_scale_percent, delta);
        if next == self.font_size && next_scale == self.ui_scale_percent {
            return;
        }
        self.font_size = next;
        self.ui_scale_percent = next_scale;
        self.home_view.update(cx, |h, cx| h.set_font_size(next, cx));
        self.terminal_view
            .update(cx, |t, cx| t.set_font_size(next, cx));
        self.mark_session_dirty();
        cx.notify();
    }

    pub(crate) fn reset_zoom(&mut self, cx: &mut Context<Self>) {
        let target = self
            .config
            .font_size
            .clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE);
        self.font_size = target;
        self.ui_scale_percent = clamp_ui_scale(self.config.ui_scale_percent);
        self.home_view
            .update(cx, |h, cx| h.set_font_size(target, cx));
        self.terminal_view
            .update(cx, |t, cx| t.set_font_size(target, cx));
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
        self.session_dirty
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub(crate) fn on_global_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ks = &event.keystroke;
        match crate::modal_keys::active_overlay_dispatch_layer(
            self.active_modal.is_some(),
            self.palette_open,
            self.active_popover != ActivePopover::None,
        ) {
            crate::modal_keys::OverlayDispatchLayer::Modal => {
                let has_cmd_mod = ks.modifiers.control || ks.modifiers.alt || ks.modifiers.platform;
                self.handle_modal_key(ks.key.as_str(), has_cmd_mod, window, cx);
                return;
            }
            crate::modal_keys::OverlayDispatchLayer::CommandPalette => {
                self.handle_palette_key(ks.key.as_str(), window, cx);
                return;
            }
            crate::modal_keys::OverlayDispatchLayer::Popover if ks.key == "escape" => {
                self.active_popover = ActivePopover::None;
                cx.stop_propagation();
                cx.notify();
                return;
            }
            _ => {}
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
        let on_home = self.active_tab == NavTabId::Home;
        match action {
            ShortcutAction::NewPane => self.handle_add_button(window, cx),
            ShortcutAction::ClosePane if on_term => self
                .terminal_view
                .update(cx, |t, cx| t.close_focused_group(window, cx)),
            ShortcutAction::ClosePane if on_home => self
                .home_view
                .update(cx, |h, cx| h.close_focused_pane(window, cx)),
            ShortcutAction::ClosePane => {}
            ShortcutAction::FocusPrevPane if on_term => self.terminal_view.update(cx, |t, cx| {
                t.focus_relative(FocusDirection::Prev, window, cx)
            }),
            ShortcutAction::FocusPrevPane if on_home => self.home_view.update(cx, |h, cx| {
                h.focus_relative(FocusDirection::Prev, window, cx)
            }),
            ShortcutAction::FocusPrevPane => {}
            ShortcutAction::FocusNextPane if on_term => self.terminal_view.update(cx, |t, cx| {
                t.focus_relative(FocusDirection::Next, window, cx)
            }),
            ShortcutAction::FocusNextPane if on_home => self.home_view.update(cx, |h, cx| {
                h.focus_relative(FocusDirection::Next, window, cx)
            }),
            ShortcutAction::FocusNextPane => {}
            ShortcutAction::ZoomPane if on_term => self
                .terminal_view
                .update(cx, |t, cx| t.toggle_zoom(window, cx)),
            ShortcutAction::ZoomPane if on_home => {
                self.home_view.update(cx, |h, cx| h.toggle_zoom(window, cx))
            }
            ShortcutAction::ZoomPane => {}
            ShortcutAction::ZoomIn => self.adjust_font_size(1, cx),
            ShortcutAction::ZoomOut => self.adjust_font_size(-1, cx),
            ShortcutAction::ZoomReset => self.reset_zoom(cx),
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
            ShortcutAction::CommandPalette => self.toggle_command_palette(window, cx),
        }
        cx.notify();
    }
}
