use crate::theme::ui_px as px;
use gpui::{FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::theme::{
    CONTROL_HEIGHT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD,
    SPACE_SM, ThemeTokens,
};
use crate::views::tasks_view::{TaskRunState, TasksView};

pub(crate) fn render_output_panel(
    view: &TasksView,
    theme: &ThemeTokens,
) -> impl IntoElement + use<> {
    let Some(task) = view.selected_task() else {
        return div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .text_size(px(FONT_SIZE_STATUS))
            .text_color(theme.text_dim)
            .child("Select a task to view output or click Run.");
    };
    let (badge_text, badge_color, body_text) = match view.runs.get(&task.id) {
        Some(TaskRunState::Running { .. }) => (
            "Running…".to_string(),
            theme.status_busy,
            "Executing off-UI…".to_string(),
        ),
        Some(TaskRunState::Finished(res)) => {
            let code = res
                .exit_code
                .map_or_else(|| "signal".to_string(), |c| format!("exit {c}"));
            let label = format!("{code} · {}ms", res.duration_ms);
            let color = if res.is_success() {
                theme.status_ready
            } else {
                theme.status_error
            };
            let mut txt = if res.output.is_empty() {
                "(no output)".to_string()
            } else {
                res.output.clone()
            };
            if res.is_truncated {
                txt.push_str("\n… (output truncated at 256 KB)");
            }
            (label, color, txt)
        }
        Some(TaskRunState::FailedStart(err)) => (
            "Failed to start".to_string(),
            theme.status_error,
            err.clone(),
        ),
        None => (
            "Ready".to_string(),
            theme.text_muted,
            format!(
                "Detail: {}\nClick Run to execute or → Pane to paste command (without Enter).",
                task.detail
            ),
        ),
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(SPACE_LG))
                .py(px(SPACE_SM))
                .border_b_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_pane_header)
                .child(
                    div()
                        .text_size(px(FONT_SIZE_STATUS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(task.display_command.clone()),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(badge_color)
                        .child(badge_text),
                ),
        )
        .child(
            div()
                .id("tasks-output-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(SPACE_LG))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_primary)
                .child(body_text),
        )
}

pub(crate) fn pill_btn(
    id: impl Into<SharedString>,
    label: &'static str,
    active: bool,
    theme: &ThemeTokens,
    handler: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_MD))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if active {
            theme.border_focused
        } else {
            theme.border_subtle
        })
        .bg(if active {
            theme.bg_active_surface
        } else {
            theme.bg_overlay
        })
        .text_size(px(FONT_SIZE_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active {
            theme.accent_cyan_bright
        } else {
            theme.text_primary
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}
