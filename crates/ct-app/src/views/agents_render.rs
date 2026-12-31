use std::sync::Arc;

use ct_core::views::agents_monitor::AgentStatus;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_PROFILE, FONT_SIZE_SMALL, RADIUS_CONTROL, RADIUS_PANEL, SPACE_LG, SPACE_MD, SPACE_SM,
    SPACE_XS, ThemeTokens,
};
use crate::views::agents_rows::{count_pill, render_grouped_panes, tool_btn};
use crate::views::agents_view::{AgentsMode, AgentsView};

pub(crate) fn render_agents_view(
    view: &AgentsView,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let waiting = view
        .panes
        .iter()
        .filter(|p| p.status == AgentStatus::WaitingForYou)
        .count();
    let running = view
        .panes
        .iter()
        .filter(|p| p.status == AgentStatus::Running || p.status == AgentStatus::Starting)
        .count();
    let failed = view
        .panes
        .iter()
        .filter(|p| p.status == AgentStatus::Failed)
        .count();

    let header = render_header(view, waiting, running, failed, theme, cx);
    let catalog_bar = render_catalog_strip(view, theme, cx);
    let list_body = render_grouped_panes(view, theme, cx);

    let mut root = div()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_w_0()
        .min_h_0()
        .rounded(px(RADIUS_PANEL))
        .border_1()
        .border_color(theme.border_unfocused)
        .bg(theme.bg_window)
        .overflow_hidden()
        .child(header);

    if let Some(alert) = &view.last_alert {
        root = root.child(render_alert_banner(alert, theme, cx));
    }

    match view.mode {
        AgentsMode::Monitor => root.child(catalog_bar).child(list_body),
        AgentsMode::SharedContext => root.child(view.context_panel.clone()),
    }
}

fn render_alert_banner(
    alert: &str,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(SPACE_LG))
        .py(px(6.0))
        .border_b_1()
        .border_color(theme.status_busy)
        .bg(theme.bg_overlay)
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.status_busy)
                .child(format!("Alert: {alert}")),
        )
        .child(
            div()
                .id("agents-alert-dismiss")
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        this.last_alert = None;
                        cx.notify();
                    }),
                )
                .child("Dismiss"),
        )
}

fn render_header(
    view: &AgentsView,
    waiting: usize,
    running: usize,
    failed: usize,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let notify_label = if view.notify_enabled {
        "Notify Hidden: ON"
    } else {
        "Notify Hidden: OFF"
    };
    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(SPACE_LG))
        .py(px(SPACE_MD))
        .border_b_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_pane_header)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_MD))
                .child(
                    div()
                        .text_size(px(FONT_SIZE_PROFILE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Agents"),
                )
                .child(tool_btn(
                    "agents-mode-monitor",
                    "Monitor",
                    view.mode == AgentsMode::Monitor,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.mode = AgentsMode::Monitor;
                        cx.notify();
                    }),
                ))
                .child(tool_btn(
                    "agents-mode-context",
                    "Shared Context",
                    view.mode == AgentsMode::SharedContext,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.mode = AgentsMode::SharedContext;
                        cx.notify();
                    }),
                ))
                .child(count_pill(
                    format!("{waiting} waiting"),
                    theme.status_busy,
                    theme,
                ))
                .child(count_pill(
                    format!("{running} running"),
                    theme.status_ready,
                    theme,
                ))
                .child(count_pill(
                    format!("{failed} failed"),
                    theme.status_error,
                    theme,
                )),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(tool_btn(
                    "agents-next-waiting",
                    "Next Waiting",
                    waiting + failed > 0,
                    theme,
                    cx.listener(|this, _, window, cx| this.trigger_next_waiting(window, cx)),
                ))
                .child(tool_btn(
                    "agents-toggle-notify",
                    notify_label,
                    view.notify_enabled,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.notify_enabled = !this.notify_enabled;
                        cx.notify();
                    }),
                ))
                .child(tool_btn(
                    "agents-refresh",
                    "Refresh",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.refresh_catalog_async(cx);
                        let cb = Arc::clone(&this.on_refresh);
                        cb(cx);
                    }),
                )),
        )
}

fn render_catalog_strip(
    view: &AgentsView,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let mut row = div().flex().flex_wrap().items_center().gap(px(SPACE_SM));
    for preset in &view.catalog {
        if preset.id == "shell" {
            continue;
        }
        let item = preset.clone();
        let installed = preset.is_installed;
        row = row.child(
            div()
                .id(SharedString::from(format!("agent-cat-{}", preset.id)))
                .flex()
                .items_center()
                .gap(px(6.0))
                .px(px(SPACE_SM))
                .py(px(4.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(if installed {
                    theme.border_subtle
                } else {
                    theme.border_unfocused
                })
                .bg(theme.bg_overlay)
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(if installed {
                    theme.text_primary
                } else {
                    theme.text_dim
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        if item.is_installed {
                            let cb = Arc::clone(&this.on_launch);
                            cb(item.clone(), window, cx);
                        }
                    }),
                )
                .child(div().w(px(6.0)).h(px(6.0)).rounded_full().bg(if installed {
                    theme.status_ready
                } else {
                    theme.text_dim
                }))
                .child(preset.name.clone()),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .px(px(SPACE_LG))
        .py(px(SPACE_SM))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child("Installed AI CLIs on PATH (click green item to launch in 1 · Home)"),
        )
        .child(row)
}
