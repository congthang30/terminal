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
    modal_focus: &gpui::FocusHandle,
    theme: &ThemeTokens,
    cx: &mut gpui::Context<crate::app::CtTerminalApp>,
) -> impl IntoElement {
    let noun = if busy_count == 1 {
        "pane has"
    } else {
        "panes have"
    };
    let body = format!(
        "{busy_count} {noun} an active foreground process. Close ct-terminal and terminate them?"
    );
    let cancel_ref = cx.entity();
    let confirm_ref = cancel_ref.clone();
    render_confirm_dialog(
        "close-confirm",
        "Active processes running",
        body,
        "Close anyway",
        modal_focus,
        theme,
        move |window, cx| {
            cancel_ref.update(cx, |app, cx| {
                app.close_confirm_busy = None;
                app.restore_active_tab_focus(window, cx);
                cx.notify();
            });
        },
        move |window, cx| {
            confirm_ref.update(cx, |app, cx| app.force_quit(window, cx));
        },
    )
}

pub fn render_config_overwrite_modal(
    recovery_err: &str,
    modal_focus: &gpui::FocusHandle,
    theme: &ThemeTokens,
    cx: &mut gpui::Context<crate::app::CtTerminalApp>,
) -> impl IntoElement {
    let body = format!(
        "config.toml failed to load ({recovery_err}). Overwriting will save a timestamped backup first."
    );
    let cancel_ref = cx.entity();
    let confirm_ref = cancel_ref.clone();
    render_confirm_dialog(
        "cfg-overwrite",
        "Overwrite broken config.toml?",
        body,
        "Backup & Overwrite",
        modal_focus,
        theme,
        move |window, cx| {
            cancel_ref.update(cx, |app, cx| app.cancel_config_overwrite(window, cx));
        },
        move |window, cx| {
            confirm_ref.update(cx, |app, cx| app.confirm_config_overwrite(window, cx));
        },
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "shared focus-trapped confirmation dialog helper"
)]
fn render_confirm_dialog(
    id_prefix: &'static str,
    title: &'static str,
    body: String,
    confirm_label: &'static str,
    modal_focus: &gpui::FocusHandle,
    theme: &ThemeTokens,
    on_cancel: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
    on_confirm: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(format!("{id_prefix}-backdrop"))
        .track_focus(modal_focus)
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
                        .child(title),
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
                                .id(format!("{id_prefix}-cancel"))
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
                                .id(format!("{id_prefix}-confirm"))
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
                                .child(confirm_label),
                        ),
                ),
        )
}

impl crate::app::CtTerminalApp {
    pub(crate) fn handle_modal_key(
        &mut self,
        key: &str,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> bool {
        if self.pending_config_overwrite.is_some() {
            cx.stop_propagation();
            match key {
                "escape" => self.cancel_config_overwrite(window, cx),
                "enter" => self.confirm_config_overwrite(window, cx),
                _ => {}
            }
            return true;
        }
        if self.close_confirm_busy.is_some() {
            cx.stop_propagation();
            match key {
                "escape" => {
                    self.close_confirm_busy = None;
                    self.restore_active_tab_focus(window, cx);
                    cx.notify();
                }
                "enter" => self.force_quit(window, cx),
                _ => {}
            }
            return true;
        }
        false
    }
}
