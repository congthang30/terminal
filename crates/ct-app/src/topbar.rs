use crate::theme::ui_px as px;
use ct_core::config::resolve_avatar_path;
use gpui::{Context, FontWeight, MouseButton, MouseDownEvent, div, img, prelude::*, svg};

use crate::app::CtTerminalApp;
use crate::assets::AVATAR_PLACEHOLDER_PATH;
use crate::nav::{NavTabId, render_nav_strip};
use crate::theme::{
    AVATAR_SIZE, COMPACT_NAV_BREAKPOINT, FONT_SIZE_PROFILE, FONT_SIZE_TAB, GAP_TOPBAR_ACTIONS,
    ICON_LG, ICON_MD, RADIUS_AVATAR, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS,
    TOPBAR_DIVIDER_HEIGHT, TOPBAR_HEIGHT, ThemeTokens,
};

pub fn render_topbar(
    app: &CtTerminalApp,
    viewport_width: f32,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let theme = &app.theme;
    let profile_btn = render_profile_trigger(app, theme, cx);
    let divider = div()
        .w(px(1.0))
        .h(px(TOPBAR_DIVIDER_HEIGHT))
        .bg(theme.border_subtle)
        .flex_shrink_0();
    let nav_strip = render_nav_strip(app, viewport_width, theme, cx);
    let actions = render_topbar_actions(app, viewport_width, theme, cx);

    div()
        .id("topbar-drag-region")
        .flex()
        .items_center()
        .h(px(TOPBAR_HEIGHT))
        .min_h(px(TOPBAR_HEIGHT))
        .px(px(SPACE_SM))
        .gap(px(SPACE_MD))
        .on_mouse_down(MouseButton::Left, |event: &MouseDownEvent, window, _| {
            if event.click_count == 2 {
                window.zoom_window();
            } else {
                window.start_window_move();
            }
        })
        .child(profile_btn)
        .child(divider)
        .child(nav_strip)
        .child(actions)
}

fn render_profile_trigger(
    app: &CtTerminalApp,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement + use<> {
    let avatar_el = build_avatar_image(app.config.avatar_path.as_deref());
    div()
        .id("profile-trigger")
        .flex()
        .items_center()
        .gap(px(SPACE_SM))
        .max_w(px(200.0))
        .px(px(SPACE_SM))
        .py(px(SPACE_XS))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .flex_shrink_0()
        .text_color(theme.text_primary)
        .text_size(px(FONT_SIZE_PROFILE))
        .font_weight(FontWeight::SEMIBOLD)
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, _, cx| {
                cx.stop_propagation();
                this.toggle_profile_popover(cx);
            }),
        )
        .child(avatar_el)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(app.profile_name.clone()),
        )
        .child(
            svg()
                .path("icons/chevron-down.svg")
                .size(px(ICON_MD))
                .text_color(theme.text_muted)
                .flex_shrink_0(),
        )
}

fn render_topbar_actions(
    app: &CtTerminalApp,
    viewport_width: f32,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement + use<> {
    let rail_active = app.sidebar_open;
    let show_rail_btn = viewport_width >= COMPACT_NAV_BREAKPOINT;
    div()
        .flex()
        .items_center()
        .gap(px(GAP_TOPBAR_ACTIONS))
        .ml_auto()
        .flex_shrink_0()
        .when(show_rail_btn, |el| {
            el.child(
                div()
                    .id("topbar-rail")
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(if rail_active {
                        theme.border_focused
                    } else {
                        theme.border_subtle
                    })
                    .bg(if rail_active {
                        theme.bg_active_surface
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .text_size(px(FONT_SIZE_TAB))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if rail_active {
                        theme.text_primary
                    } else {
                        theme.text_muted
                    })
                    .hover(|s| s.bg(theme.bg_hover).text_color(theme.text_primary))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            cx.stop_propagation();
                            this.toggle_sidebar_rail(cx);
                        }),
                    )
                    .child("Rail"),
            )
        })
        .child(
            div()
                .id("topbar-cmd")
                .flex()
                .items_center()
                .justify_center()
                .h(px(32.0))
                .px(px(10.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(if app.palette_open {
                    theme.border_focused
                } else {
                    theme.border_subtle
                })
                .bg(if app.palette_open {
                    theme.bg_active_surface
                } else {
                    gpui::transparent_black()
                })
                .cursor_pointer()
                .text_size(px(FONT_SIZE_TAB))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if app.palette_open {
                    theme.text_primary
                } else {
                    theme.text_muted
                })
                .hover(|s| s.bg(theme.bg_hover).text_color(theme.text_primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        cx.stop_propagation();
                        this.toggle_command_palette(window, cx);
                    }),
                )
                .child("Cmd"),
        )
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
        ))
}

fn build_avatar_image(custom_path: Option<&str>) -> gpui::Img {
    let base = match resolve_avatar_path(custom_path) {
        Some(path) => img(path),
        None => img(AVATAR_PLACEHOLDER_PATH),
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
        .w(px(32.0))
        .h(px(32.0))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .text_color(theme.text_primary)
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(MouseButton::Left, handler)
        .child(
            svg()
                .path(icon_path)
                .size(px(ICON_LG))
                .text_color(theme.text_primary),
        )
}
