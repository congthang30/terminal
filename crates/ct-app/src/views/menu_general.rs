use crate::theme::ui_px as px;
use ct_core::config::resolve_avatar_path;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, img, prelude::*};

use crate::assets::AVATAR_PLACEHOLDER_PATH;
use crate::theme::{
    AVATAR_PREVIEW_SIZE, CONTROL_HEIGHT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, MAX_TERM_FONT_SIZE,
    MAX_UI_SCALE_PERCENT, MIN_TERM_FONT_SIZE, MIN_UI_SCALE_PERCENT, RADIUS_AVATAR, RADIUS_CONTROL,
    SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens, UI_SCALE_SETTINGS_STEP,
};
use crate::views::menu_view::MenuView;

pub(crate) fn render_general_section(
    view: &MenuView,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let avatar_raw = view.avatar_input.read(cx).value().trim().to_string();
    let avatar_resolved = resolve_avatar_path(Some(&avatar_raw));
    let avatar_missing = !avatar_raw.is_empty() && avatar_resolved.is_none();
    let avatar_img = match avatar_resolved {
        Some(path) => img(path),
        None => img(AVATAR_PLACEHOLDER_PATH),
    }
    .w(px(AVATAR_PREVIEW_SIZE))
    .h(px(AVATAR_PREVIEW_SIZE))
    .rounded(px(RADIUS_AVATAR));

    div()
        .id("menu-general-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p(px(SPACE_LG))
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(720.0))
                .gap(px(SPACE_MD))
                .child(render_avatar_card(view, avatar_img, avatar_missing, theme))
                .child(render_font_size_card(view.draft.font_size, theme, cx))
                .child(render_ui_scale_card(view.draft.ui_scale_percent, theme, cx)),
        )
}

fn render_avatar_card(
    view: &MenuView,
    avatar_img: gpui::Img,
    avatar_missing: bool,
    theme: &ThemeTokens,
) -> impl IntoElement {
    let mut box_el = div()
        .flex()
        .flex_col()
        .gap(px(SPACE_SM))
        .pb(px(SPACE_MD))
        .border_b_1()
        .border_color(if avatar_missing {
            theme.status_error
        } else {
            theme.border_subtle
        })
        .child(section_label(
            "Avatar Image Path (optional, supports ~/…)",
            theme,
        ))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_MD))
                .child(avatar_img)
                .child(div().flex_1().child(view.avatar_input.clone())),
        );
    if avatar_missing {
        box_el = box_el.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.status_error)
                .child("File does not exist — clear path or point to an existing image."),
        );
    }
    box_el
}

fn render_font_size_card(
    font_size: u16,
    theme: &ThemeTokens,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .pb(px(SPACE_MD))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(section_label("Default Terminal Font Size", theme))
                .child(hint_text(
                    format!("Range {MIN_TERM_FONT_SIZE}–{MAX_TERM_FONT_SIZE} px (applies live)."),
                    theme,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(action_btn(
                    "font-dec",
                    "−",
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.draft.font_size = this
                            .draft
                            .font_size
                            .saturating_sub(1)
                            .max(MIN_TERM_FONT_SIZE);
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .w(px(56.0))
                        .text_center()
                        .text_size(px(FONT_SIZE_STATUS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.accent_cyan_bright)
                        .child(format!("{font_size} px")),
                )
                .child(action_btn(
                    "font-inc",
                    "+",
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.draft.font_size = (this.draft.font_size + 1).min(MAX_TERM_FONT_SIZE);
                        cx.notify();
                    }),
                )),
        )
}

fn render_ui_scale_card(
    ui_scale_percent: u16,
    theme: &ThemeTokens,
    cx: &mut Context<MenuView>,
) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_between()
        .pb(px(SPACE_MD))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(section_label("Default UI Zoom Scale", theme))
                .child(hint_text(
                    format!(
                        "Range {MIN_UI_SCALE_PERCENT}%–{MAX_UI_SCALE_PERCENT}% (Ctrl+= / Ctrl+- zooms both UI and terminal)."
                    ),
                    theme,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(action_btn(
                    "ui-scale-dec",
                    "−",
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.draft.ui_scale_percent = this
                            .draft
                            .ui_scale_percent
                            .saturating_sub(UI_SCALE_SETTINGS_STEP)
                            .max(MIN_UI_SCALE_PERCENT);
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .w(px(56.0))
                        .text_center()
                        .text_size(px(FONT_SIZE_STATUS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.accent_cyan_bright)
                        .child(format!("{ui_scale_percent}%")),
                )
                .child(action_btn(
                    "ui-scale-inc",
                    "+",
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.draft.ui_scale_percent = (this.draft.ui_scale_percent
                            + UI_SCALE_SETTINGS_STEP)
                            .min(MAX_UI_SCALE_PERCENT);
                        cx.notify();
                    }),
                )),
        )
}

pub(crate) fn section_label(
    text: impl Into<SharedString>,
    theme: &ThemeTokens,
) -> impl IntoElement {
    div()
        .text_size(px(FONT_SIZE_STATUS))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(text.into())
}

pub(crate) fn hint_text(text: impl Into<SharedString>, theme: &ThemeTokens) -> impl IntoElement {
    div()
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(theme.text_muted)
        .child(text.into())
}

pub(crate) fn action_btn(
    id: impl Into<SharedString>,
    label: &'static str,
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
        .border_color(theme.border_subtle)
        .bg(theme.bg_overlay)
        .text_size(px(FONT_SIZE_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover).border_color(theme.border_focused))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}

pub(crate) fn header_btn(
    id: &'static str,
    label: &'static str,
    primary: bool,
    theme: &ThemeTokens,
    handler: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let (border, bg, fg) = if primary {
        (
            theme.border_focused,
            theme.bg_active_surface,
            theme.accent_cyan_bright,
        )
    } else {
        (theme.border_subtle, theme.bg_overlay, theme.text_primary)
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_MD))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(border)
        .bg(bg)
        .text_size(px(FONT_SIZE_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(fg)
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}
