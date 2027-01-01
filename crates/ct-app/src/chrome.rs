use crate::theme::ui_px as px;
use gpui::{CursorStyle, MouseButton, ResizeEdge, div, prelude::*};

use crate::theme::{
    FONT_SIZE_PROFILE, FONT_SIZE_STATUS, MODAL_WIDTH, RADIUS_CONTROL, RADIUS_PANEL,
    RESIZE_CORNER_SIZE, RESIZE_EDGE_SIZE, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XL, ThemeTokens,
};

pub fn render_resize_strips() -> impl IntoElement {
    let strips: [(&'static str, ResizeEdge, CursorStyle); 8] = [
        ("edge-n", ResizeEdge::Top, CursorStyle::ResizeUpDown),
        ("edge-s", ResizeEdge::Bottom, CursorStyle::ResizeUpDown),
        ("edge-w", ResizeEdge::Left, CursorStyle::ResizeLeftRight),
        ("edge-e", ResizeEdge::Right, CursorStyle::ResizeLeftRight),
        (
            "edge-nw",
            ResizeEdge::TopLeft,
            CursorStyle::ResizeUpLeftDownRight,
        ),
        (
            "edge-ne",
            ResizeEdge::TopRight,
            CursorStyle::ResizeUpRightDownLeft,
        ),
        (
            "edge-sw",
            ResizeEdge::BottomLeft,
            CursorStyle::ResizeUpRightDownLeft,
        ),
        (
            "edge-se",
            ResizeEdge::BottomRight,
            CursorStyle::ResizeUpLeftDownRight,
        ),
    ];

    let mut layer = div().absolute().inset_0();
    for (id, edge, cursor) in strips {
        let base = div().id(id).absolute().cursor(cursor);
        let positioned = match edge {
            ResizeEdge::Top => base
                .top_0()
                .left(px(RESIZE_CORNER_SIZE))
                .right(px(RESIZE_CORNER_SIZE))
                .h(px(RESIZE_EDGE_SIZE)),
            ResizeEdge::Bottom => base
                .bottom_0()
                .left(px(RESIZE_CORNER_SIZE))
                .right(px(RESIZE_CORNER_SIZE))
                .h(px(RESIZE_EDGE_SIZE)),
            ResizeEdge::Left => base
                .left_0()
                .top(px(RESIZE_CORNER_SIZE))
                .bottom(px(RESIZE_CORNER_SIZE))
                .w(px(RESIZE_EDGE_SIZE)),
            ResizeEdge::Right => base
                .right_0()
                .top(px(RESIZE_CORNER_SIZE))
                .bottom(px(RESIZE_CORNER_SIZE))
                .w(px(RESIZE_EDGE_SIZE)),
            ResizeEdge::TopLeft => base
                .top_0()
                .left_0()
                .w(px(RESIZE_CORNER_SIZE))
                .h(px(RESIZE_CORNER_SIZE)),
            ResizeEdge::TopRight => base
                .top_0()
                .right_0()
                .w(px(RESIZE_CORNER_SIZE))
                .h(px(RESIZE_CORNER_SIZE)),
            ResizeEdge::BottomLeft => base
                .bottom_0()
                .left_0()
                .w(px(RESIZE_CORNER_SIZE))
                .h(px(RESIZE_CORNER_SIZE)),
            ResizeEdge::BottomRight => base
                .bottom_0()
                .right_0()
                .w(px(RESIZE_CORNER_SIZE))
                .h(px(RESIZE_CORNER_SIZE)),
        };
        layer = layer.child(
            positioned.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            }),
        );
    }
    layer
}

pub fn render_app_close_modal(
    busy_count: usize,
    theme: &ThemeTokens,
    cx: &mut gpui::Context<crate::app::CtTerminalApp>,
) -> impl IntoElement {
    let cancel_ref = cx.entity();
    let confirm_ref = cancel_ref.clone();
    render_close_confirm_modal(
        busy_count,
        theme,
        move |_, cx| {
            cancel_ref.update(cx, |app, cx| {
                app.close_confirm_busy = None;
                cx.notify();
            });
        },
        move |window, cx| {
            confirm_ref.update(cx, |app, cx| app.force_quit(window, cx));
        },
    )
}

pub fn render_close_confirm_modal(
    busy_count: usize,
    theme: &ThemeTokens,
    on_cancel: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    on_confirm: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let noun = if busy_count == 1 {
        "pane has"
    } else {
        "panes have"
    };
    let body = format!(
        "{busy_count} {noun} an active foreground process. Close ct-terminal and terminate them?"
    );

    div()
        .id("close-confirm-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.bg_backdrop)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_MD))
                .w(px(MODAL_WIDTH))
                .p(px(SPACE_XL))
                .rounded(px(RADIUS_PANEL))
                .bg(theme.bg_overlay)
                .border_1()
                .border_color(theme.border_focused)
                .shadow(theme.popover_shadow())
                .child(
                    div()
                        .text_size(px(FONT_SIZE_PROFILE))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Active processes running"),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_STATUS))
                        .text_color(theme.text_muted)
                        .child(body),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(SPACE_SM))
                        .pt(px(SPACE_SM))
                        .child(
                            div()
                                .id("modal-cancel")
                                .px(px(SPACE_LG))
                                .py(px(SPACE_SM))
                                .rounded(px(RADIUS_CONTROL))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .text_color(theme.text_primary)
                                .text_size(px(FONT_SIZE_STATUS))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    on_cancel(window, cx);
                                })
                                .child("Cancel"),
                        )
                        .child(
                            div()
                                .id("modal-confirm")
                                .px(px(SPACE_LG))
                                .py(px(SPACE_SM))
                                .rounded(px(RADIUS_CONTROL))
                                .border_1()
                                .border_color(theme.status_error)
                                .bg(theme.bg_danger_surface)
                                .text_color(theme.text_primary)
                                .text_size(px(FONT_SIZE_STATUS))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                                    cx.stop_propagation();
                                    on_confirm(window, cx);
                                })
                                .child("Close anyway"),
                        ),
                ),
        )
}

pub fn render_config_overwrite_modal(
    recovery_err: &str,
    theme: &ThemeTokens,
    cx: &mut Context<crate::app::CtTerminalApp>,
) -> impl IntoElement {
    let body = format!(
        "config.toml failed to load ({recovery_err}). Overwriting will save a backup to config.toml.bak first."
    );
    div()
        .id("config-overwrite-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.bg_backdrop)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(SPACE_MD))
                .w(px(MODAL_WIDTH))
                .p(px(SPACE_XL))
                .rounded(px(RADIUS_PANEL))
                .bg(theme.bg_overlay)
                .border_1()
                .border_color(theme.border_danger)
                .shadow(theme.popover_shadow())
                .child(
                    div()
                        .text_size(px(FONT_SIZE_PROFILE))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Overwrite broken config.toml?"),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_STATUS))
                        .text_color(theme.text_muted)
                        .child(body),
                )
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(SPACE_SM))
                        .pt(px(SPACE_SM))
                        .child(
                            div()
                                .id("cfg-overwrite-cancel")
                                .px(px(SPACE_LG))
                                .py(px(SPACE_SM))
                                .rounded(px(RADIUS_CONTROL))
                                .border_1()
                                .border_color(theme.border_subtle)
                                .text_color(theme.text_primary)
                                .text_size(px(FONT_SIZE_STATUS))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.cancel_config_overwrite(cx);
                                    }),
                                )
                                .child("Cancel"),
                        )
                        .child(
                            div()
                                .id("cfg-overwrite-confirm")
                                .px(px(SPACE_LG))
                                .py(px(SPACE_SM))
                                .rounded(px(RADIUS_CONTROL))
                                .border_1()
                                .border_color(theme.status_error)
                                .bg(theme.bg_danger_surface)
                                .text_color(theme.text_primary)
                                .text_size(px(FONT_SIZE_STATUS))
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(|this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.confirm_config_overwrite(cx);
                                    }),
                                )
                                .child("Backup & Overwrite"),
                        ),
                ),
        )
}
