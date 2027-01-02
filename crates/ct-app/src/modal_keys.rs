use ct_core::config_types::AppConfig;
use gpui::{Context, FocusHandle, Focusable, MouseButton, Window, div, prelude::*};

use crate::app::CtTerminalApp;
use crate::nav::ActivePopover;
use crate::theme::{
    FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_SM, ThemeTokens, ui_px as px,
};
use crate::workspace_picker::PendingConfigAction;

#[derive(Debug, Clone)]
pub(crate) enum ActiveModal {
    CloseWindow {
        busy_count: usize,
    },
    UnsavedQuit {
        failed_workspaces: Vec<String>,
    },
    ConfigOverwrite {
        config: Box<AppConfig>,
        action: PendingConfigAction,
    },
}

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

pub(crate) fn should_capture_prior_focus(
    candidate: &FocusHandle,
    modal_focus: &FocusHandle,
    palette_focus: &FocusHandle,
) -> bool {
    candidate != modal_focus && candidate != palette_focus
}

impl CtTerminalApp {
    pub(crate) fn capture_prior_focus_if_eligible(&mut self, window: &Window, cx: &gpui::App) {
        if self.prior_modal_focus.is_some() {
            return;
        }
        let palette_focus = self.palette_query.read(cx).focus_handle(cx);
        if let Some(focused) = window.focused(cx)
            && should_capture_prior_focus(&focused, &self.modal_focus, &palette_focus)
        {
            self.prior_modal_focus = Some(focused);
            self.prior_palette_focus = None;
        } else if let Some(prev) = self.prior_palette_focus.take() {
            self.prior_modal_focus = Some(prev);
        }
    }

    pub(crate) fn open_modal(
        &mut self,
        modal: ActiveModal,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.active_popover = ActivePopover::None;
        self.modal_confirm_focused = false;
        if let Some(win) = window {
            if self.active_modal.is_none() {
                self.capture_prior_focus_if_eligible(win, cx);
            }
            self.modal_focus.focus(win, cx);
        }
        self.active_modal = Some(modal);
        cx.notify();
    }

    pub(crate) fn restore_focus_after_modal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(prev) = self.prior_modal_focus.take() {
            prev.focus(window, cx);
        } else {
            self.restore_active_tab_focus(window, cx);
        }
    }

    pub(crate) fn close_modal_and_restore_focus(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_modal = None;
        self.modal_confirm_focused = false;
        self.restore_focus_after_modal(window, cx);
        cx.notify();
    }

    pub(crate) fn handle_modal_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(modal) = self.active_modal.as_ref() else {
            return false;
        };
        let is_overwrite = matches!(modal, ActiveModal::ConfigOverwrite { .. });
        let is_unsaved_quit = matches!(modal, ActiveModal::UnsavedQuit { .. });
        cx.stop_propagation();
        if is_unsaved_quit && key.eq_ignore_ascii_case("r") {
            self.try_save_and_quit(window, cx);
            return true;
        }
        match decide_modal_key(key, self.modal_confirm_focused) {
            ModalKeyOutcome::ToggleFocus => {
                self.modal_confirm_focused = !self.modal_confirm_focused;
                cx.notify();
            }
            ModalKeyOutcome::Cancel if is_overwrite => self.cancel_config_overwrite(window, cx),
            ModalKeyOutcome::Confirm if is_overwrite => self.confirm_config_overwrite(window, cx),
            ModalKeyOutcome::Cancel => self.close_modal_and_restore_focus(window, cx),
            ModalKeyOutcome::Confirm if is_unsaved_quit => self.quit_without_saving(window, cx),
            ModalKeyOutcome::Confirm => self.force_quit(window, cx),
            ModalKeyOutcome::Ignore => {}
        }
        true
    }
}

pub fn render_active_modal(
    app: &CtTerminalApp,
    cx: &mut Context<CtTerminalApp>,
) -> Option<gpui::AnyElement> {
    match app.active_modal.as_ref()? {
        ActiveModal::CloseWindow { busy_count } => Some(
            crate::chrome::render_app_close_modal(
                *busy_count,
                &app.modal_focus,
                app.modal_confirm_focused,
                &app.theme,
                cx,
            )
            .into_any_element(),
        ),
        ActiveModal::UnsavedQuit { failed_workspaces } => Some(
            render_unsaved_quit_modal(
                failed_workspaces,
                &app.modal_focus,
                app.modal_confirm_focused,
                &app.theme,
                cx,
            )
            .into_any_element(),
        ),
        ActiveModal::ConfigOverwrite { .. } => {
            let err = app
                .config_recovery_error
                .as_deref()
                .unwrap_or("invalid config");
            Some(
                crate::chrome::render_config_overwrite_modal(
                    err,
                    &app.modal_focus,
                    app.modal_confirm_focused,
                    &app.theme,
                    cx,
                )
                .into_any_element(),
            )
        }
    }
}

fn render_unsaved_quit_modal(
    failed_workspaces: &[String],
    modal_focus: &FocusHandle,
    confirm_focused: bool,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let names = failed_workspaces.join(", ");
    let body = format!(
        "Could not save session for: {names}. Press R or click Retry Save to try again, Cancel to keep working, or Quit Without Saving."
    );
    let (cancel_ref, retry_ref, confirm_ref) = (cx.entity(), cx.entity(), cx.entity());
    let retry_btn = div()
        .id("unsaved-quit-retry")
        .px(px(SPACE_LG))
        .py(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border_focus_ring)
        .text_color(theme.text_primary)
        .text_size(px(FONT_SIZE_STATUS))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            cx.stop_propagation();
            retry_ref.update(cx, |app, cx| app.try_save_and_quit(window, cx));
        })
        .child("Retry Save");
    crate::chrome::render_confirm_dialog(
        "unsaved-quit",
        "Session save failed before quitting",
        body,
        "Quit Without Saving",
        Some(retry_btn.into_any_element()),
        modal_focus,
        confirm_focused,
        theme,
        move |window, cx| {
            cancel_ref.update(cx, |app, cx| app.close_modal_and_restore_focus(window, cx));
        },
        move |window, cx| {
            confirm_ref.update(cx, |app, cx| app.quit_without_saving(window, cx));
        },
    )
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
