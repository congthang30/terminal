use ct_core::opener::open_external_url;
use ct_core::views::ports::PortEntry;
use gpui::{
    Context, FontWeight, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px,
};

use crate::theme::{
    CONTROL_HEIGHT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, ROW_BTN_HEIGHT, SPACE_MD,
    SPACE_SM, SPACE_XS, TOOLBAR_BTN_MIN_W, ThemeTokens,
};
use crate::views::ports_view::PortsView;

pub(crate) fn render_ports_table(
    filtered: Vec<PortEntry>,
    theme: &ThemeTokens,
    cx: &mut Context<PortsView>,
) -> impl IntoElement {
    let mut table = div()
        .id("ports-table-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .px(px(SPACE_MD))
                .py(px(SPACE_SM))
                .border_b_1()
                .border_color(theme.border_subtle)
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_dim)
                .child(div().w(px(80.0)).child("PORT"))
                .child(div().w(px(80.0)).child("PROTO"))
                .child(div().w(px(150.0)).child("ADDRESS"))
                .child(div().w(px(90.0)).child("PID"))
                .child(div().w(px(160.0)).child("PROCESS"))
                .child(div().flex_1().child("COMMAND"))
                .child(div().w(px(140.0)).child("ACTIONS")),
        );

    if filtered.is_empty() {
        return table.child(
            div()
                .p(px(SPACE_MD))
                .text_size(px(FONT_SIZE_STATUS))
                .text_color(theme.text_dim)
                .child("No listening ports match the current filter."),
        );
    }

    for (idx, entry) in filtered.into_iter().enumerate() {
        let mut actions = div().flex().items_center().gap(px(SPACE_XS)).w(px(140.0));
        if entry.protocol.starts_with("TCP") {
            let host = if entry.address == "0.0.0.0" || entry.address == "::" {
                "127.0.0.1".to_string()
            } else if entry.address.contains(':') {
                format!("[{}]", entry.address)
            } else {
                entry.address.clone()
            };
            let url = format!("http://{host}:{}", entry.port);
            actions = actions.child(port_action_btn(
                format!("pt-open-{idx}"),
                "Open",
                false,
                theme,
                cx.listener(move |this, _, _, cx| {
                    if let Err(err) = open_external_url(&url) {
                        this.status_note = err.to_string();
                        cx.notify();
                    }
                }),
            ));
        }
        if let Some(pid) = entry.pid {
            actions = actions.child(port_action_btn(
                format!("pt-kill-{idx}"),
                "Kill",
                true,
                theme,
                cx.listener(move |this, _, _, cx| this.kill_pid(pid, cx)),
            ));
        }
        table = table.child(
            div()
                .flex()
                .items_center()
                .px(px(SPACE_MD))
                .py(px(SPACE_SM))
                .border_b_1()
                .border_color(theme.border_subtle)
                .text_size(px(FONT_SIZE_SMALL))
                .child(
                    div()
                        .w(px(80.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.accent_cyan)
                        .child(entry.port.to_string()),
                )
                .child(
                    div()
                        .w(px(80.0))
                        .text_color(theme.text_muted)
                        .child(entry.protocol),
                )
                .child(
                    div()
                        .w(px(150.0))
                        .text_color(theme.text_primary)
                        .child(entry.address),
                )
                .child(
                    div()
                        .w(px(90.0))
                        .text_color(theme.text_dim)
                        .child(entry.pid.map_or_else(|| "—".to_string(), |p| p.to_string())),
                )
                .child(
                    div()
                        .w(px(160.0))
                        .text_color(theme.text_primary)
                        .overflow_hidden()
                        .child(entry.process_name.unwrap_or_else(|| "system".to_string())),
                )
                .child(
                    div()
                        .flex_1()
                        .text_color(theme.text_muted)
                        .overflow_hidden()
                        .child(entry.command_line.unwrap_or_else(|| "—".to_string())),
                )
                .child(actions),
        );
    }
    table
}

pub(crate) fn port_filter_btn(
    id: &'static str,
    label: &'static str,
    active: bool,
    theme: &ThemeTokens,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(CONTROL_HEIGHT))
        .min_w(px(TOOLBAR_BTN_MIN_W))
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
        .text_size(px(FONT_SIZE_STATUS))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if active {
            theme.accent_cyan_bright
        } else {
            theme.text_primary
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover).border_color(theme.border_focused))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}

fn port_action_btn(
    id: String,
    label: &'static str,
    danger: bool,
    theme: &ThemeTokens,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .justify_center()
        .h(px(ROW_BTN_HEIGHT))
        .min_w(px(54.0))
        .px(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if danger {
            theme.status_error
        } else {
            theme.border_subtle
        })
        .bg(if danger {
            theme.bg_danger_surface
        } else {
            theme.bg_overlay
        })
        .text_size(px(FONT_SIZE_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover).border_color(theme.border_focused))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}
