use gpui::{Context, FocusHandle, MouseButton, div, prelude::*};

use crate::app::CtTerminalApp;
use crate::modal_keys::ActiveModal;
use crate::theme::{
    FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_SM, ThemeTokens, ui_px as px,
};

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
        ActiveModal::UnsavedQuit {
            write_failed,
            recovery_dirty,
            backup_errors,
            ..
        } => Some(
            render_unsaved_quit_modal(
                write_failed,
                recovery_dirty,
                backup_errors,
                &app.modal_focus,
                app.modal_confirm_focused,
                &app.theme,
                cx,
            )
            .into_any_element(),
        ),
        ActiveModal::DiscardRecoveryUnload { workspaces, .. } => Some(
            render_discard_unload_modal(
                workspaces,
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
    write_failed: &[String],
    recovery_dirty: &[String],
    backup_errors: &[(String, String)],
    modal_focus: &FocusHandle,
    confirm_focused: bool,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let only_recovery = write_failed.is_empty() && !recovery_dirty.is_empty();
    let mut parts = Vec::new();
    let mut hints = Vec::new();
    if !write_failed.is_empty() {
        parts.push(format!("Disk save failed: {}.", write_failed.join(", ")));
        hints.push("Retry Save (R)");
    }
    if !recovery_dirty.is_empty() {
        parts.push(format!(
            "Protected recovery changes: {}.",
            recovery_dirty.join(", ")
        ));
        hints.push("Backup & Save (B)");
    }
    if !backup_errors.is_empty() {
        let msgs: Vec<&str> = backup_errors.iter().map(|(_, m)| m.as_str()).collect();
        parts.push(format!("Backup failed: {}.", msgs.join(" | ")));
    }
    let body = format!(
        "{} Use {}, Cancel to keep working, or Quit Without Saving.",
        parts.join(" "),
        hints.join(" / ")
    );
    let (cancel_ref, confirm_ref) = (cx.entity(), cx.entity());
    let mut extra_actions = Vec::new();
    if !write_failed.is_empty() {
        let retry_ref = cx.entity();
        extra_actions.push(modal_action_btn(
            "unsaved-quit-retry",
            "Retry Save",
            theme,
            move |window, cx| {
                retry_ref.update(cx, |app, cx| app.try_save_and_quit(window, cx));
            },
        ));
    }
    if !recovery_dirty.is_empty() {
        let backup_ref = cx.entity();
        extra_actions.push(modal_action_btn(
            "unsaved-quit-backup",
            "Backup & Save",
            theme,
            move |window, cx| {
                backup_ref.update(cx, |app, cx| {
                    app.backup_and_save_recovery_and_quit(window, cx)
                });
            },
        ));
    }
    crate::chrome::render_confirm_dialog(
        "unsaved-quit",
        if only_recovery {
            "Unsaved recovery changes"
        } else {
            "Session save failed before quitting"
        },
        body,
        "Quit Without Saving",
        extra_actions,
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

fn modal_action_btn(
    id: &'static str,
    label: &'static str,
    theme: &ThemeTokens,
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> gpui::AnyElement {
    div()
        .id(id)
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
            on_click(window, cx);
        })
        .child(label)
        .into_any_element()
}

fn render_discard_unload_modal(
    workspaces: &[String],
    modal_focus: &FocusHandle,
    confirm_focused: bool,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let body = format!(
        "Recovery workspace(s) have unsaved in-RAM changes: {}. Unloading will discard those in-RAM edits while keeping the protected session file untouched.",
        workspaces.join(", ")
    );
    let (cancel_ref, confirm_ref) = (cx.entity(), cx.entity());
    crate::chrome::render_confirm_dialog(
        "discard-recovery-unload",
        "Discard unsaved recovery changes?",
        body,
        "Discard & Unload",
        Vec::new(),
        modal_focus,
        confirm_focused,
        theme,
        move |window, cx| {
            cancel_ref.update(cx, |app, cx| app.close_modal_and_restore_focus(window, cx));
        },
        move |window, cx| {
            confirm_ref.update(cx, |app, cx| {
                app.confirm_discard_recovery_unload(window, cx)
            });
        },
    )
}
