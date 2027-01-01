use crate::theme::ui_px as px;
use gpui::{
    App, Div, FontWeight, MouseButton, MouseDownEvent, SharedString, Stateful, Window, div,
    prelude::*,
};

use crate::theme::{
    CONTROL_HEIGHT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, RADIUS_SM, ROW_BTN_HEIGHT,
    SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonTone {
    Secondary,
    Primary,
    Ghost,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeTone {
    Neutral,
    Ready,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeTone {
    Error,
}

pub fn ui_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    tone: ButtonTone,
    compact: bool,
    theme: &ThemeTokens,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let height = if compact {
        ROW_BTN_HEIGHT
    } else {
        CONTROL_HEIGHT
    };
    let (bg, border, text) = match tone {
        ButtonTone::Primary => (
            theme.bg_active_surface,
            theme.border_focused,
            theme.text_primary,
        ),
        ButtonTone::Secondary => (theme.bg_overlay, theme.border_subtle, theme.text_primary),
        ButtonTone::Ghost => (theme.bg_window, theme.border_unfocused, theme.text_muted),
        ButtonTone::Danger => (
            theme.bg_danger_surface,
            theme.border_danger,
            theme.status_error,
        ),
    };
    let hover_bg = if tone == ButtonTone::Danger {
        theme.bg_danger_surface
    } else {
        theme.bg_hover
    };
    let hover_border = if tone == ButtonTone::Danger {
        theme.status_error
    } else {
        theme.border_focus_ring
    };

    div()
        .id(id.into())
        .flex()
        .items_center()
        .justify_center()
        .h(px(height))
        .px(px(if compact { SPACE_SM } else { SPACE_MD }))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(px(if compact {
            FONT_SIZE_SMALL
        } else {
            FONT_SIZE_STATUS
        }))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(text)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |s| s.bg(hover_bg).border_color(hover_border))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label.into())
}

pub fn ui_badge(label: impl Into<SharedString>, tone: BadgeTone, theme: &ThemeTokens) -> Div {
    let (bg, border, text) = match tone {
        BadgeTone::Neutral => (theme.bg_overlay, theme.border_subtle, theme.text_muted),
        BadgeTone::Ready => (
            theme.bg_success_surface,
            theme.status_ready,
            theme.status_ready,
        ),
    };
    div()
        .px(px(SPACE_SM))
        .py(px(2.0))
        .rounded(px(RADIUS_SM))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(px(FONT_SIZE_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(text)
        .whitespace_nowrap()
        .child(label.into())
}

pub fn ui_notice(
    tone: NoticeTone,
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    theme: &ThemeTokens,
) -> Div {
    let (bg, border, fg) = match tone {
        NoticeTone::Error => (
            theme.bg_danger_surface,
            theme.border_danger,
            theme.status_error,
        ),
    };
    let detail_str: SharedString = detail.into();
    let mut box_el = div()
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .px(px(SPACE_MD))
        .py(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(border)
        .bg(bg)
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(fg)
                .child(title.into()),
        );
    if !detail_str.is_empty() {
        box_el = box_el.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_primary)
                .child(detail_str),
        );
    }
    box_el
}

pub fn ui_empty_state(
    title: impl Into<SharedString>,
    detail: impl Into<SharedString>,
    theme: &ThemeTokens,
) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(SPACE_SM))
        .p(px(SPACE_LG))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(title.into()),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(detail.into()),
        )
}
