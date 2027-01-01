pub(crate) use crate::app_lifecycle::build_session_state;
use ct_core::config::{
    save_session_with_policy, save_workspace_session_guarded, try_recover_global_session,
    workspace_session_slug,
};
use ct_core::config_types::WorkspaceProfileConfig;
use ct_core::layout::{FocusDirection, LayoutPreset};
use ct_core::shortcuts::{KeyInput, ShortcutAction, match_global_shortcut};
use gpui::{Context, KeyDownEvent, Window};

use crate::app::CtTerminalApp;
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
            self.open_modal(
                crate::modal_keys::ActiveModal::CloseWindow { busy_count: busy },
                Some(window),
                cx,
            );
            return;
        }
        self.force_quit(window, cx);
    }

    pub fn force_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active_modal = None;
        self.save_all_sessions_now(cx);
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

    pub fn is_workspace_cached(&self, workspace: &WorkspaceProfileConfig) -> bool {
        let key = workspace_session_slug(&workspace.name, &workspace.root_path);
        self.cached_workspaces.contains_key(&key)
    }

    pub fn unload_workspace(&mut self, workspace: &WorkspaceProfileConfig, cx: &mut Context<Self>) {
        let key = workspace_session_slug(&workspace.name, &workspace.root_path);
        let Some(ws) = self.cached_workspaces.remove(&key) else {
            return;
        };
        let in_recovery =
            self.is_workspace_in_session_recovery(&ws.profile_name, &ws.workspace_root);
        if !in_recovery {
            let session = build_session_state(
                &ws.profile_name,
                &ws.workspace_root,
                ws.font_size,
                &ws.theme_id,
                &ws.home_view,
                &ws.terminal_view,
                &ws.review_view,
                ws.shared_context.clone(),
                cx,
            );
            if let Err(err) = save_workspace_session_guarded(&session, in_recovery) {
                tracing::warn!(error = %err, "failed to save unloaded workspace session");
            }
        }
        let prefix = format!("{}:", workspace_session_slug("ws", &ws.workspace_root));
        self.shared_runtime.unregister_workspace_panes(&prefix);
        ws.home_view.update(cx, |home, cx| home.terminate_all(cx));
        ws.terminal_view
            .update(cx, |term, cx| term.terminate_all(cx));
        cx.notify();
    }

    pub fn unload_all_cached_workspaces(&mut self, cx: &mut Context<Self>) {
        if self.cached_workspaces.is_empty() {
            return;
        }
        self.save_all_sessions_now(cx);
        self.terminate_cached_workspaces(cx);
        cx.notify();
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
        if let Ok(mut guard) = self.session_dirty.lock() {
            *guard = true;
        }
    }

    pub(crate) fn flush_session_if_dirty(&mut self, cx: &gpui::App) {
        let is_dirty = self
            .session_dirty
            .lock()
            .map(|mut guard| std::mem::replace(&mut *guard, false))
            .unwrap_or(false);
        if is_dirty {
            self.save_session_now(cx);
        }
    }

    pub(crate) fn save_session_now(&mut self, cx: &gpui::App) {
        let in_recovery =
            self.is_workspace_in_session_recovery(&self.profile_name, &self.workspace_root);
        if in_recovery {
            return;
        }
        let session = build_session_state(
            &self.profile_name,
            &self.workspace_root,
            self.font_size,
            &self.theme_id,
            &self.home_view,
            &self.terminal_view,
            &self.review_view,
            Some(self.agents_view.read(cx).export_context_state(cx)),
            cx,
        );
        match save_session_with_policy(&session, in_recovery, self.global_session_protected) {
            Ok(()) if self.global_session_protected => {
                if let Ok(true) = try_recover_global_session(&session) {
                    self.global_session_protected = false;
                }
            }
            Ok(()) => {}
            Err(err) => {
                // Protect session.toml if saving this workspace's local file failed.
                self.global_session_protected = true;
                tracing::warn!(error = %err, "failed to save session; protecting global session");
            }
        }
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
                self.handle_modal_key(ks.key.as_str(), window, cx);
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
