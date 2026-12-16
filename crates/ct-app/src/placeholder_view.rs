use gpui::{FontWeight, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, FONT_SIZE_TITLE, MODAL_WIDTH, RADIUS_CONTROL, RADIUS_PANEL,
    SPACE_2XL, SPACE_2XS, SPACE_MD, SPACE_SM, ThemeTokens,
};

pub fn render_placeholder_view(digit: &str, label: &str, theme: &ThemeTokens) -> impl IntoElement {
    div()
        .flex()
        .flex_1()
        .size_full()
        .items_center()
        .justify_center()
        .rounded(px(RADIUS_PANEL))
        .border_1()
        .border_color(theme.border_unfocused)
        .bg(theme.bg_window)
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(SPACE_MD))
                .max_w(px(MODAL_WIDTH))
                .p(px(SPACE_2XL))
                .child(
                    div()
                        .px(px(SPACE_SM))
                        .py(px(SPACE_2XS))
                        .rounded(px(RADIUS_CONTROL))
                        .border_1()
                        .border_color(theme.border_cyan)
                        .text_color(theme.accent_cyan)
                        .text_size(px(FONT_SIZE_SMALL))
                        .child(format!("View {digit}")),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_TITLE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(format!("{digit} · {label}")),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_STATUS))
                        .text_color(theme.text_muted)
                        .child("Coming soon in M5+"),
                ),
        )
}
