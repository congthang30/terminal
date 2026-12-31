use std::sync::Arc;

use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_PROFILE, FONT_SIZE_SMALL, RADIUS_CONTROL, RADIUS_PANEL, SPACE_LG, SPACE_MD, SPACE_SM,
    SPACE_XS, ThemeTokens,
};
use crate::views::agents_rows::{render_grouped_panes, tool_btn};
use crate::views::agents_view::{AgentsMode, AgentsView};

pub(crate) fn render_agents_view(
    view: &AgentsView,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement {
    let theme = &view.theme;
    let header = render_header(view, theme, cx);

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
        AgentsMode::Monitor => root
            .when(view.show_details, |el| {
                el.child(render_options(view, theme, cx))
            })
            .child(render_catalog_strip(view, theme, cx))
            .child(render_grouped_panes(view, theme, cx)),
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
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let mut header = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .px(px(SPACE_LG))
        .py(px(SPACE_MD))
        .border_b_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_pane_header)
        .child(
            div()
                .text_size(px(FONT_SIZE_PROFILE))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Agents"),
        );
    for (mode, id, label) in [
        (AgentsMode::Monitor, "agents-mode-monitor", "Activity"),
        (
            AgentsMode::SharedContext,
            "agents-mode-context",
            "Shared Context",
        ),
    ] {
        header = header.child(tool_btn(
            id,
            label,
            view.mode == mode,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.mode = mode;
                cx.notify();
            }),
        ));
    }
    if view.mode == AgentsMode::Monitor {
        header = header
            .child(div().flex_1())
            .child(render_monitor_actions(view, theme, cx));
    }
    header
}

fn render_monitor_actions(
    view: &AgentsView,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let attention = view
        .panes
        .iter()
        .filter(|p| p.status.needs_attention())
        .count();
    let mut actions = div().flex().items_center().gap(px(SPACE_SM));
    if attention > 0 {
        actions = actions.child(tool_btn(
            "agents-next-waiting",
            if attention == 1 {
                "Needs attention"
            } else {
                "Next issue"
            },
            true,
            theme,
            cx.listener(|this, _, window, cx| this.trigger_next_waiting(window, cx)),
        ));
    }
    actions.child(tool_btn(
        "agents-details",
        if view.show_details {
            "Hide details"
        } else {
            "Details"
        },
        view.show_details,
        theme,
        cx.listener(|this, _, _, cx| {
            this.show_details = !this.show_details;
            cx.notify();
        }),
    ))
}

fn render_options(
    view: &AgentsView,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let notify_label = if view.notify_enabled {
        "Desktop alerts on"
    } else {
        "Desktop alerts off"
    };
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .px(px(SPACE_LG))
        .pt(px(SPACE_SM))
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
            "Rescan agents",
            false,
            theme,
            cx.listener(|this, _, _, cx| {
                this.refresh_catalog_async(cx);
                let cb = Arc::clone(&this.on_refresh);
                cb(cx);
            }),
        ))
}

fn render_catalog_strip(
    view: &AgentsView,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let mut row = div().flex().flex_wrap().items_center().gap(px(SPACE_SM));
    let mut has_agents = false;
    for preset in view
        .catalog
        .iter()
        .filter(|item| item.id != "shell" && item.is_installed)
    {
        has_agents = true;
        row = row.child(launch_button(preset.clone(), theme, cx));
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
                .child(if has_agents {
                    "Launch in Home"
                } else if view.catalog.is_empty() {
                    "Looking for agents…"
                } else {
                    "No agents found. After installation, open Details and select Rescan agents."
                }),
        )
        .child(row)
}

fn launch_button(
    item: ct_core::views::agents::AgentCliPreset,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    div()
        .id(format!("agent-cat-{}", item.id))
        .px(px(SPACE_MD))
        .py(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_overlay)
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(theme.text_primary)
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .child(item.name.clone())
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                let cb = Arc::clone(&this.on_launch);
                cb(item.clone(), window, cx);
            }),
        )
}
