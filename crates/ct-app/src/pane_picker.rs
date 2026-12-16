use gpui::{Context, MouseButton, SharedString, div, prelude::*, px, svg};

use crate::assets::pane_icon_asset;
use crate::home_view::HomeView;
use crate::pane_tile::HomePaneRecord;
use crate::theme::{
    FONT_SIZE_SMALL, ICON_MD, PANE_HEADER_HEIGHT, RADIUS_CONTROL, SPACE_2XS, SPACE_SM, SPACE_XS,
    ThemeTokens,
};

pub const PANE_ICON_OPTIONS: [(&str, &str); 7] = [
    ("none", "None"),
    ("folder", "Folder"),
    ("file", "File"),
    ("terminal", "Terminal"),
    ("cpu", "CPU"),
    ("bot", "Agent"),
    ("sparkles", "Spark"),
];

pub const WATERMARK_OPTIONS: [(&str, &str); 3] = [
    ("none", "No watermark"),
    ("swirl", "Swirl"),
    ("terminal", "Terminal"),
];

pub fn render_icon_watermark_picker(
    rec: &HomePaneRecord,
    theme: &ThemeTokens,
    cx: &mut Context<HomeView>,
) -> impl IntoElement {
    let pane_id = rec.id.clone();
    let mut icon_row = div().flex().items_center().gap(px(SPACE_XS));
    for (icon_id, _label) in PANE_ICON_OPTIONS {
        let is_active = rec.icon == icon_id;
        let pid = pane_id.clone();
        let next_icon = icon_id.to_string();
        let chip = div()
            .id(SharedString::from(format!(
                "pick-icon-{}-{icon_id}",
                pid.as_str()
            )))
            .flex()
            .items_center()
            .justify_center()
            .w(px(26.0))
            .h(px(26.0))
            .rounded(px(RADIUS_CONTROL))
            .cursor_pointer()
            .bg(if is_active {
                theme.bg_active_surface
            } else {
                gpui::transparent_black()
            })
            .hover(|s| s.bg(theme.bg_hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.set_pane_icon(&pid, next_icon.clone(), window, cx);
                }),
            )
            .child(match pane_icon_asset(icon_id) {
                Some(asset) => svg()
                    .path(asset)
                    .size(px(ICON_MD))
                    .text_color(theme.accent_cyan)
                    .into_any_element(),
                None => div()
                    .text_color(theme.text_muted)
                    .child("—")
                    .into_any_element(),
            });
        icon_row = icon_row.child(chip);
    }

    let mut wm_col = div().flex().flex_col().gap(px(SPACE_2XS));
    for (wm_id, label) in WATERMARK_OPTIONS {
        let is_active = rec.watermark == wm_id;
        let pid = pane_id.clone();
        let next_wm = wm_id.to_string();
        let row = div()
            .id(SharedString::from(format!(
                "pick-wm-{}-{wm_id}",
                pid.as_str()
            )))
            .px(px(SPACE_SM))
            .py(px(SPACE_XS))
            .rounded(px(RADIUS_CONTROL))
            .cursor_pointer()
            .text_size(px(FONT_SIZE_SMALL))
            .bg(if is_active {
                theme.bg_active_surface
            } else {
                gpui::transparent_black()
            })
            .text_color(if is_active {
                theme.accent_cyan_bright
            } else {
                theme.text_primary
            })
            .hover(|s| s.bg(theme.bg_hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.set_pane_watermark(&pid, next_wm.clone(), window, cx);
                }),
            )
            .child(if wm_id == "none" {
                label.to_string()
            } else {
                format!("Watermark: {label}")
            });
        wm_col = wm_col.child(row);
    }

    div()
        .id(SharedString::from(format!(
            "pane-picker-{}",
            pane_id.as_str()
        )))
        .absolute()
        .top(px(PANE_HEADER_HEIGHT + 2.0))
        .left(px(SPACE_SM))
        .flex()
        .flex_col()
        .gap(px(SPACE_SM))
        .p(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .bg(theme.bg_overlay)
        .border_1()
        .border_color(theme.border_cyan)
        .shadow(theme.popover_shadow())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(icon_row)
        .child(wm_col)
}
