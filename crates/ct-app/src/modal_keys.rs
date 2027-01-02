use ct_core::config_types::AppConfig;
use gpui::{Context, FocusHandle, Focusable, Window};

use crate::app::CtTerminalApp;
use crate::nav::ActivePopover;
use crate::workspace_picker::PendingConfigAction;

#[derive(Debug, Clone)]
pub(crate) enum ActiveModal {
    CloseWindow {
        busy_count: usize,
    },
    UnsavedQuit {
        write_failed: Vec<String>,
        recovery_dirty: Vec<String>,
        recovery_dirty_slugs: Vec<String>,
        backup_errors: Vec<(String, String)>,
    },
    DiscardRecoveryUnload {
        target: crate::session_unload::PendingUnloadTarget,
        workspaces: Vec<String>,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UnsavedQuitShortcut {
    RetrySave,
    BackupAndSave,
    None,
}

pub(crate) fn retain_unresolved_backup_errors(
    existing: Vec<(String, String)>,
    recovery_dirty_slugs: &[String],
) -> Vec<(String, String)> {
    existing
        .into_iter()
        .filter(|(slug, _)| recovery_dirty_slugs.iter().any(|s| s == slug))
        .collect()
}

pub(crate) fn decide_unsaved_quit_shortcut(
    key: &str,
    has_cmd_modifier: bool,
    has_write_fail: bool,
    has_recovery_dirty: bool,
) -> UnsavedQuitShortcut {
    if has_cmd_modifier {
        return UnsavedQuitShortcut::None;
    }
    if key.eq_ignore_ascii_case("r") && has_write_fail {
        UnsavedQuitShortcut::RetrySave
    } else if key.eq_ignore_ascii_case("b") && has_recovery_dirty {
        UnsavedQuitShortcut::BackupAndSave
    } else {
        UnsavedQuitShortcut::None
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
        has_cmd_modifier: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(modal) = self.active_modal.as_ref() else {
            return false;
        };
        let is_overwrite = matches!(modal, ActiveModal::ConfigOverwrite { .. });
        let is_discard_unload = matches!(modal, ActiveModal::DiscardRecoveryUnload { .. });
        let (is_unsaved_quit, has_write_fail, has_recovery_dirty) = match modal {
            ActiveModal::UnsavedQuit {
                write_failed,
                recovery_dirty,
                ..
            } => (true, !write_failed.is_empty(), !recovery_dirty.is_empty()),
            _ => (false, false, false),
        };
        cx.stop_propagation();
        if is_unsaved_quit {
            match decide_unsaved_quit_shortcut(
                key,
                has_cmd_modifier,
                has_write_fail,
                has_recovery_dirty,
            ) {
                UnsavedQuitShortcut::RetrySave => {
                    self.try_save_and_quit(window, cx);
                    return true;
                }
                UnsavedQuitShortcut::BackupAndSave => {
                    self.backup_and_save_recovery_and_quit(window, cx);
                    return true;
                }
                UnsavedQuitShortcut::None => {}
            }
        }
        match decide_modal_key(key, self.modal_confirm_focused) {
            ModalKeyOutcome::ToggleFocus => {
                self.modal_confirm_focused = !self.modal_confirm_focused;
                cx.notify();
            }
            ModalKeyOutcome::Cancel if is_overwrite => self.cancel_config_overwrite(window, cx),
            ModalKeyOutcome::Confirm if is_overwrite => self.confirm_config_overwrite(window, cx),
            ModalKeyOutcome::Cancel => self.close_modal_and_restore_focus(window, cx),
            ModalKeyOutcome::Confirm if is_discard_unload => {
                self.confirm_discard_recovery_unload(window, cx);
            }
            ModalKeyOutcome::Confirm if is_unsaved_quit => self.quit_without_saving(window, cx),
            ModalKeyOutcome::Confirm => self.force_quit(window, cx),
            ModalKeyOutcome::Ignore => {}
        }
        true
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
    fn unsaved_quit_shortcuts_never_rebind_retry_key_to_backup_save() {
        use UnsavedQuitShortcut as S;
        assert_eq!(
            decide_unsaved_quit_shortcut("r", false, true, true),
            S::RetrySave
        );
        assert_eq!(
            decide_unsaved_quit_shortcut("r", false, false, true),
            S::None
        );
        assert_eq!(
            decide_unsaved_quit_shortcut("b", false, false, true),
            S::BackupAndSave
        );
        assert_eq!(
            decide_unsaved_quit_shortcut("b", false, true, false),
            S::None
        );
        // Ctrl+B / Alt+B / Ctrl+R must NEVER fire modal single-key shortcuts.
        assert_eq!(decide_unsaved_quit_shortcut("b", true, true, true), S::None);
        assert_eq!(decide_unsaved_quit_shortcut("r", true, true, true), S::None);
    }

    #[test]
    fn retry_save_retains_unresolved_backup_errors_by_slug() {
        let existing = vec![
            ("beta-slug".into(), "Beta: permission denied".into()),
            ("gamma-slug".into(), "Gamma: disk full".into()),
        ];
        let retained = retain_unresolved_backup_errors(existing, &["beta-slug".into()]);
        assert_eq!(
            retained,
            vec![("beta-slug".into(), "Beta: permission denied".into())]
        );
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
