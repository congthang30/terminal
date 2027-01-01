use crate::theme::ui_px as px;
use gpui::{div, prelude::*};

use crate::theme::{FONT_SIZE_SMALL, FONT_SIZE_STATUS, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens};

const MAX_DIFF_LINES: usize = 2_000;

pub fn render_colorized_diff(diff: &str, theme: &ThemeTokens) -> impl IntoElement {
    if diff.trim().is_empty() {
        return div()
            .flex()
            .flex_1()
            .size_full()
            .items_center()
            .justify_center()
            .p(px(SPACE_LG))
            .text_size(px(FONT_SIZE_STATUS))
            .text_color(theme.text_dim)
            .child("Select a changed file or commit to inspect diff")
            .into_any_element();
    }

    let mut col = div()
        .id("git-diff-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .overflow_y_scroll()
        .p(px(SPACE_MD))
        .gap(px(1.0));

    for line in diff.lines().take(MAX_DIFF_LINES) {
        let (bg, fg) = if line.starts_with('+') && !line.starts_with("+++") {
            (theme.bg_diff_add, theme.diff_add_text)
        } else if line.starts_with('-') && !line.starts_with("---") {
            (theme.bg_diff_del, theme.diff_del_text)
        } else if line.starts_with("@@") {
            (theme.bg_active_surface, theme.accent_cyan)
        } else if line.starts_with("diff ") || line.starts_with("+++") || line.starts_with("---") {
            (gpui::transparent_black(), theme.text_muted)
        } else {
            (gpui::transparent_black(), theme.text_primary)
        };

        col = col.child(
            div()
                .w_full()
                .px(px(SPACE_SM))
                .py(px(1.0))
                .bg(bg)
                .text_color(fg)
                .text_size(px(FONT_SIZE_SMALL))
                .whitespace_nowrap()
                .child(if line.is_empty() {
                    " ".to_string()
                } else {
                    line.to_string()
                }),
        );
    }

    col.into_any_element()
}
