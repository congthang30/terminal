use crate::theme::ui_px as px;
use ct_core::views::review::{ReviewHunk, is_file_reviewed, is_hunk_reviewed};
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::theme::{
    CONTROL_HEIGHT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD,
    SPACE_SM, ThemeTokens,
};
use crate::views::review_view::ReviewView;

pub(crate) fn render_diff_pane(
    view: &ReviewView,
    theme: &ThemeTokens,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement + use<> {
    let Some(file) = view.selected_file() else {
        return div()
            .flex()
            .flex_1()
            .items_center()
            .justify_center()
            .text_size(px(FONT_SIZE_STATUS))
            .text_color(theme.text_dim)
            .child("Select an uncommitted file to inspect read-only unified diff.");
    };
    let done = is_file_reviewed(file, &view.marks);
    let top_bar = div()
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
                .child(format!("{}  (read-only)", file.path)),
        )
        .child(pill_btn(
            "rev-mark-file",
            if done {
                "✓ File Reviewed"
            } else {
                "Mark File Reviewed"
            },
            done,
            theme,
            cx.listener(|this, _, _, cx| this.toggle_selected_file_reviewed(cx)),
        ));

    let mut hunks_col = div().flex().flex_col().gap(px(SPACE_MD)).p(px(SPACE_LG));
    if file.hunks.is_empty() {
        hunks_col = hunks_col.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No textual diff hunks (binary or empty change)."),
        );
    }
    for hunk in &file.hunks {
        let h_done = is_hunk_reviewed(file, &hunk.hash, &view.marks);
        hunks_col = hunks_col.child(render_hunk_card(hunk, h_done, theme, cx));
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(top_bar)
        .child(
            div()
                .id("review-diff-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(hunks_col),
        )
}

fn render_hunk_card(
    hunk: &ReviewHunk,
    is_done: bool,
    theme: &ThemeTokens,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement + use<> {
    let hash = hunk.hash.clone();
    let mut lines_el = div().flex().flex_col().p(px(SPACE_SM)).gap(px(1.0));
    for line in &hunk.lines {
        let color = if line.starts_with('+') {
            theme.status_ready
        } else if line.starts_with('-') {
            theme.status_error
        } else {
            theme.text_primary
        };
        lines_el = lines_el.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(color)
                .whitespace_nowrap()
                .child(line.clone()),
        );
    }

    div()
        .flex()
        .flex_col()
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if is_done {
            theme.status_ready
        } else {
            theme.border_subtle
        })
        .bg(theme.bg_overlay)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(SPACE_MD))
                .py(px(4.0))
                .border_b_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_pane_header)
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.accent_cyan)
                        .child(hunk.header.clone()),
                )
                .child(pill_btn(
                    SharedString::from(format!("rev-hunk-{}", hunk.index)),
                    if is_done { "✓ Reviewed" } else { "Mark Hunk" },
                    is_done,
                    theme,
                    cx.listener(move |this, _, _, cx| this.toggle_hunk(&hash, cx)),
                )),
        )
        .child(lines_el)
}

pub(crate) fn pill_btn(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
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
        .child(label.into())
}
