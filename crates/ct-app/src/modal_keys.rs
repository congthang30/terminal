use gpui::{Context, Window};

use crate::app::CtTerminalApp;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModalKeyOutcome {
    ToggleFocus,
    Cancel,
    Confirm,
    Ignore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OverlayDispatchLayer {
    Modal,
    CommandPalette,
    Popover,
    GlobalShortcut,
}

pub(crate) fn active_overlay_dispatch_layer(
    modal_open: bool,
    palette_open: bool,
    popover_open: bool,
) -> OverlayDispatchLayer {
    if modal_open {
        OverlayDispatchLayer::Modal
    } else if palette_open {
        OverlayDispatchLayer::CommandPalette
    } else if popover_open {
        OverlayDispatchLayer::Popover
    } else {
        OverlayDispatchLayer::GlobalShortcut
    }
}

pub(crate) fn decide_modal_key(key: &str, confirm_focused: bool) -> ModalKeyOutcome {
    match key {
        "tab" | "left" | "right" => ModalKeyOutcome::ToggleFocus,
        "escape" => ModalKeyOutcome::Cancel,
        "enter" | "space" if confirm_focused => ModalKeyOutcome::Confirm,
        "enter" | "space" => ModalKeyOutcome::Cancel,
        _ => ModalKeyOutcome::Ignore,
    }
}

impl CtTerminalApp {
    pub(crate) fn handle_modal_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let is_overwrite = self.pending_config_overwrite.is_some();
        let is_close = self.close_confirm_busy.is_some();
        if !is_overwrite && !is_close {
            return false;
        }
        cx.stop_propagation();
        match decide_modal_key(key, self.modal_confirm_focused) {
            ModalKeyOutcome::ToggleFocus => {
                self.modal_confirm_focused = !self.modal_confirm_focused;
                cx.notify();
            }
            ModalKeyOutcome::Cancel if is_overwrite => self.cancel_config_overwrite(window, cx),
            ModalKeyOutcome::Confirm if is_overwrite => self.confirm_config_overwrite(window, cx),
            ModalKeyOutcome::Cancel => {
                self.close_confirm_busy = None;
                self.modal_confirm_focused = false;
                self.restore_active_tab_focus(window, cx);
                cx.notify();
            }
            ModalKeyOutcome::Confirm => self.force_quit(window, cx),
            ModalKeyOutcome::Ignore => {}
        }
        true
    }

    pub(crate) fn start_background_timers(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut tick_count: u64 = 0;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                tick_count = tick_count.wrapping_add(1);
                let keep_going = this.update(cx, |app, cx| {
                    app.clock_hhmm = ct_core::pty::platform::local_clock_hhmm();
                    if tick_count % 2 == 1 {
                        app.poll_agents_now(cx);
                        app.poll_context_sync_now(cx);
                    }
                    cx.notify();
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(350))
                    .await;
                let keep_going = this.update(cx, |app, cx| {
                    app.drain_pending_font_delta(cx);
                    app.flush_session_if_dirty(cx);
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "snapshots all per-workspace view entities into SessionState"
)]
pub(crate) fn build_session_state(
    profile_name: &str,
    workspace_root: &str,
    font_size: u16,
    theme_id: &str,
    home_view: &gpui::Entity<crate::home_view::HomeView>,
    terminal_view: &gpui::Entity<crate::views::terminal_view::TerminalView>,
    review_view: &gpui::Entity<crate::views::review_view::ReviewView>,
    shared_context: Option<ct_core::config_types::SavedContextState>,
    cx: &gpui::App,
) -> ct_core::config_types::SessionState {
    let home = home_view.read(cx);
    ct_core::config_types::SessionState {
        active_workspace: profile_name.to_string(),
        workspace_root: workspace_root.to_string(),
        layout_preset: home.layout_preset.as_str().to_string(),
        main_split_ratio: home.main_split_ratio,
        focused_pane_id: home
            .focused_pane_id
            .as_ref()
            .map(|p| p.as_str().to_string())
            .unwrap_or_default(),
        font_size: Some(font_size),
        theme: Some(theme_id.to_string()),
        panes: home.saved_panes(cx),
        terminal: Some(terminal_view.read(cx).export_saved(cx)),
        review: Some(review_view.read(cx).export_marks()),
        shared_context,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modal_keyboard_defaults_to_safe_cancel_and_toggles_with_tab() {
        assert_eq!(decide_modal_key("enter", false), ModalKeyOutcome::Cancel);
        assert_eq!(decide_modal_key("space", false), ModalKeyOutcome::Cancel);
        assert_eq!(decide_modal_key("tab", false), ModalKeyOutcome::ToggleFocus);
        assert_eq!(decide_modal_key("enter", true), ModalKeyOutcome::Confirm);
        assert_eq!(decide_modal_key("escape", true), ModalKeyOutcome::Cancel);
        assert_eq!(decide_modal_key("p", false), ModalKeyOutcome::Ignore);
    }

    #[test]
    fn modal_priority_beats_command_palette_and_popovers() {
        assert_eq!(
            active_overlay_dispatch_layer(true, true, true),
            OverlayDispatchLayer::Modal
        );
        assert_eq!(
            active_overlay_dispatch_layer(false, true, true),
            OverlayDispatchLayer::CommandPalette
        );
        assert_eq!(
            active_overlay_dispatch_layer(false, false, true),
            OverlayDispatchLayer::Popover
        );
        assert_eq!(
            active_overlay_dispatch_layer(false, false, false),
            OverlayDispatchLayer::GlobalShortcut
        );
    }
}
