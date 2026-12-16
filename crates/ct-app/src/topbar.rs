use std::path::PathBuf;

use gpui::{
    Context, FontWeight, MouseButton, MouseDownEvent, SharedString, div, img, prelude::*, px, svg,
};

use crate::app::CtTerminalApp;
use crate::assets::AVATAR_PLACEHOLDER_PATH;
use crate::nav::{NAV_TABS, NavTabId, format_spaced_title};
use crate::theme::{
    AVATAR_SIZE, FONT_SIZE_PROFILE, FONT_SIZE_TAB, FONT_SIZE_TITLE, GAP_TABS, GAP_TOPBAR_ACTIONS,
    ICON_LG, ICON_MD, RADIUS_AVATAR, RADIUS_CONTROL, SPACE_2XL, SPACE_2XS, SPACE_MD, SPACE_SM,
    SPACE_XL, SPACE_XS, TOPBAR_DIVIDER_HEIGHT, TOPBAR_HEIGHT, ThemeTokens,
};

pub fn render_topbar(app: &CtTerminalApp, cx: &mut Context<CtTerminalApp>) -> impl IntoElement {
    let theme = &app.theme;
    let avatar_el = build_avatar_image(app.config.avatar_path.as_deref());
    let profile_btn = div()
        .id("profile-trigger")
        .flex()
        .items_center()
        .gap(px(SPACE_MD))
        .px(px(SPACE_SM))
        .py(px(SPACE_XS))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .text_color(theme.accent_cyan)
        .text_size(px(FONT_SIZE_PROFILE))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(|s| s.bg(theme.bg_hover).text_color(theme.accent_cyan_bright))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_profile_popover(cx);
            }),
        )
        .child(avatar_el)
        .child(app.profile_name.clone())
        .child(
            svg()
                .path("icons/chevron-down.svg")
                .size(px(ICON_MD))
                .text_color(theme.accent_cyan),
        );

    let divider = div()
        .w(px(1.0))
        .h(px(TOPBAR_DIVIDER_HEIGHT))
        .bg(theme.border_subtle)
        .flex_shrink_0();

    let mut nav_row = div().flex().items_center().gap(px(GAP_TABS));
    for tab in NAV_TABS {
        let is_active = app.active_tab == tab.id;
        let tab_id = tab.id;
        let btn = div()
            .id(SharedString::from(format!("nav-tab-{}", tab.digit)))
            .px(px(SPACE_XS))
            .py(px(SPACE_2XS))
            .rounded(px(RADIUS_CONTROL))
            .cursor_pointer()
            .whitespace_nowrap()
            .text_size(px(FONT_SIZE_TAB))
            .font_weight(if is_active {
                FontWeight::SEMIBOLD
            } else {
                FontWeight::NORMAL
            })
            .text_color(if is_active {
                theme.accent_cyan
            } else {
                theme.text_muted
            })
            .hover(|s| s.bg(theme.bg_hover).text_color(theme.text_primary))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.select_tab(tab_id, window, cx);
                }),
            )
            .child(format!("{} · {}", tab.digit, tab.label));
        nav_row = nav_row.child(btn);
    }

    let center = div()
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(SPACE_SM))
        .min_w_0()
        .child(
            div()
                .text_size(px(FONT_SIZE_TITLE))
                .font_weight(FontWeight::BOLD)
                .text_color(theme.text_primary)
                .whitespace_nowrap()
                .child(format_spaced_title(&app.config.app_title)),
        )
        .child(nav_row);

    let actions = div()
        .flex()
        .items_center()
        .gap(px(GAP_TOPBAR_ACTIONS))
        .ml_auto()
        .flex_shrink_0()
        .child(action_icon_button(
            "topbar-add",
            "icons/plus.svg",
            theme,
            cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.handle_add_button(window, cx);
            }),
        ))
        .child(action_icon_button(
            "topbar-layout",
            "icons/layout-grid.svg",
            theme,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_layout_popover(cx);
            }),
        ))
        .child(action_icon_button(
            "topbar-menu",
            "icons/menu.svg",
            theme,
            cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.select_tab(NavTabId::Menu, window, cx);
            }),
        ))
        .child(action_icon_button(
            "topbar-close",
            "icons/close.svg",
            theme,
            cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.request_close_window(window, cx);
            }),
        ));

    div()
        .id("topbar-drag-region")
        .flex()
        .items_center()
        .h(px(TOPBAR_HEIGHT))
        .min_h(px(TOPBAR_HEIGHT))
        .px(px(SPACE_MD))
        .gap(px(SPACE_XL))
        .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
            if event.click_count == 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
        .child(profile_btn)
        .child(divider)
        .child(center)
        .child(actions)
}

fn build_avatar_image(custom_path: Option<&str>) -> gpui::Img {
    let base = match custom_path.map(str::trim).filter(|p| !p.is_empty()) {
        Some(path) if PathBuf::from(path).is_file() => img(PathBuf::from(path)),
        _ => img(AVATAR_PLACEHOLDER_PATH),
    };
    base.w(px(AVATAR_SIZE))
        .h(px(AVATAR_SIZE))
        .rounded(px(RADIUS_AVATAR))
        .flex_shrink_0()
}

fn action_icon_button(
    id: &'static str,
    icon_path: &'static str,
    theme: &ThemeTokens,
    handler: impl Fn(&MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .w(px(SPACE_2XL))
        .h(px(SPACE_2XL))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .text_color(theme.text_primary)
        .hover(|s| s.bg(theme.bg_hover).text_color(theme.accent_cyan_bright))
        .on_mouse_down(MouseButton::Left, handler)
        .child(
            svg()
                .path(icon_path)
                .size(px(ICON_LG))
                .text_color(theme.text_primary),
        )
}
