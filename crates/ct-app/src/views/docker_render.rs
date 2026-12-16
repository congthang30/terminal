use ct_core::views::docker::{ContainerAction, DockerContainer};
use gpui::{
    Context, FontWeight, MouseButton, MouseDownEvent, SharedString, Window, div, prelude::*, px,
};

use crate::theme::{
    CONTROL_HEIGHT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, ROW_BTN_HEIGHT, SPACE_MD,
    SPACE_SM, SPACE_XS, TOOLBAR_BTN_MIN_W, ThemeTokens,
};
use crate::views::docker_view::DockerView;

pub(crate) fn render_docker_table(
    filtered: Vec<DockerContainer>,
    theme: &ThemeTokens,
    cx: &mut Context<DockerView>,
) -> impl IntoElement {
    let mut table = div()
        .id("docker-table-scroll")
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
                .child(div().w(px(220.0)).child("NAME"))
                .child(div().w(px(100.0)).child("STATE"))
                .child(div().w(px(220.0)).child("IMAGE"))
                .child(div().w(px(180.0)).child("STATUS"))
                .child(div().flex_1().child("PORTS"))
                .child(div().w(px(220.0)).child("ACTIONS")),
        );

    if filtered.is_empty() {
        return table.child(
            div()
                .p(px(SPACE_MD))
                .text_size(px(FONT_SIZE_STATUS))
                .text_color(theme.text_dim)
                .child("No Docker containers match the current filter."),
        );
    }

    for (idx, c) in filtered.into_iter().enumerate() {
        let is_running = c.state == "running";
        let (id1, n1) = (c.id.clone(), c.name.clone());
        let (id2, n2) = (c.id.clone(), c.name.clone());
        let (id3, n3) = (c.id.clone(), c.name.clone());
        let mut actions = div().flex().items_center().gap(px(SPACE_XS)).w(px(220.0));
        if is_running {
            actions = actions
                .child(docker_row_btn(
                    format!("dk-stop-{idx}"),
                    "Stop",
                    theme,
                    cx.listener(move |t, _, _, cx| {
                        t.trigger_action(id1.clone(), n1.clone(), ContainerAction::Stop, cx)
                    }),
                ))
                .child(docker_row_btn(
                    format!("dk-rst-{idx}"),
                    "Restart",
                    theme,
                    cx.listener(move |t, _, _, cx| {
                        t.trigger_action(id2.clone(), n2.clone(), ContainerAction::Restart, cx)
                    }),
                ));
        } else {
            actions = actions.child(docker_row_btn(
                format!("dk-start-{idx}"),
                "Start",
                theme,
                cx.listener(move |t, _, _, cx| {
                    t.trigger_action(id1.clone(), n1.clone(), ContainerAction::Start, cx)
                }),
            ));
        }
        actions = actions.child(docker_row_btn(
            format!("dk-logs-{idx}"),
            "Logs",
            theme,
            cx.listener(move |t, _, _, cx| t.load_logs(id3.clone(), n3.clone(), cx)),
        ));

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
                        .w(px(220.0))
                        .text_color(theme.text_primary)
                        .overflow_hidden()
                        .child(c.name),
                )
                .child(
                    div()
                        .w(px(100.0))
                        .text_color(if is_running {
                            theme.diff_add_text
                        } else {
                            theme.text_dim
                        })
                        .child(c.state),
                )
                .child(
                    div()
                        .w(px(220.0))
                        .text_color(theme.text_muted)
                        .overflow_hidden()
                        .child(c.image),
                )
                .child(
                    div()
                        .w(px(180.0))
                        .text_color(theme.text_dim)
                        .overflow_hidden()
                        .child(c.status),
                )
                .child(
                    div()
                        .flex_1()
                        .text_color(theme.text_muted)
                        .overflow_hidden()
                        .child(c.ports),
                )
                .child(actions),
        );
    }
    table
}

pub(crate) fn render_logs_drawer(
    cid: String,
    cname: String,
    logs: String,
    theme: &ThemeTokens,
    cx: &mut Context<DockerView>,
) -> impl IntoElement {
    let title = format!("Logs · {cname}");
    div()
        .flex()
        .flex_col()
        .h(px(240.0))
        .border_t_1()
        .border_color(theme.border_cyan)
        .bg(theme.bg_overlay)
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .px(px(SPACE_MD))
                .py(px(SPACE_XS))
                .border_b_1()
                .border_color(theme.border_subtle)
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.accent_cyan)
                        .child(title),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(SPACE_XS))
                        .child(docker_row_btn(
                            "dk-log-ref".to_string(),
                            "Refresh",
                            theme,
                            cx.listener(move |t, _, _, cx| {
                                t.load_logs(cid.clone(), cname.clone(), cx)
                            }),
                        ))
                        .child(docker_row_btn(
                            "dk-log-close".to_string(),
                            "Close",
                            theme,
                            cx.listener(|t, _, _, cx| {
                                t.active_logs = None;
                                cx.notify();
                            }),
                        )),
                ),
        )
        .child(
            div()
                .id("dk-logs-body")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(SPACE_SM))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(logs),
        )
}

pub(crate) fn docker_filter_btn(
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

pub(crate) fn docker_row_btn(
    id: String,
    label: &'static str,
    theme: &ThemeTokens,
    handler: impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .flex()
        .items_center()
        .justify_center()
        .h(px(ROW_BTN_HEIGHT))
        .min_w(px(56.0))
        .px(px(SPACE_SM))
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
