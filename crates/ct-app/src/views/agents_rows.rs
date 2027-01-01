use std::sync::Arc;

use crate::theme::ui_px as px;
use ct_core::views::agents_monitor::{AgentPaneSnapshot, AgentStatus, PaneSurface, SourceFidelity};
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::theme::{
    CONTROL_HEIGHT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD,
    SPACE_SM, STATUS_DOT_SIZE, ThemeTokens,
};
use crate::views::agents_view::AgentsView;

pub(crate) fn render_grouped_panes(
    view: &AgentsView,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let home_panes: Vec<&AgentPaneSnapshot> = view
        .panes
        .iter()
        .filter(|p| p.surface == PaneSurface::Home)
        .collect();
    let term_panes: Vec<&AgentPaneSnapshot> = view
        .panes
        .iter()
        .filter(|p| p.surface == PaneSurface::Terminal)
        .collect();

    let mut content = div().flex().flex_col().gap(px(SPACE_LG)).p(px(SPACE_LG));
    if view.panes.is_empty() {
        content = content.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child("Open an agent in Home or Terminal to see its activity here."),
        );
    }
    for (title, items) in [("Home", home_panes), ("Terminal", term_panes)] {
        if !items.is_empty() {
            content = content.child(render_surface_group(
                title,
                &items,
                view.show_details,
                theme,
                cx,
            ));
        }
    }

    div()
        .id("agents-panes-scroll")
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(content)
}

fn render_surface_group(
    title: &'static str,
    items: &[&AgentPaneSnapshot],
    show_details: bool,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let mut col = div().flex().flex_col().gap(px(SPACE_SM)).child(
        div()
            .text_size(px(FONT_SIZE_SMALL))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.accent_cyan)
            .child(format!("{title} ({})", items.len())),
    );
    for snap in items {
        col = col.child(render_pane_row(snap, show_details, theme, cx));
    }
    col
}

fn render_pane_row(
    snap: &AgentPaneSnapshot,
    show_details: bool,
    theme: &ThemeTokens,
    cx: &mut Context<AgentsView>,
) -> impl IntoElement + use<> {
    let (status_color, status_label) = match snap.status {
        AgentStatus::WaitingForYou => (theme.status_busy, snap.status.label()),
        AgentStatus::Running => (theme.status_ready, snap.status.label()),
        AgentStatus::Starting => (theme.accent_cyan_bright, snap.status.label()),
        AgentStatus::Idle => (theme.text_muted, snap.status.label()),
        AgentStatus::Failed => (theme.status_error, snap.status.label()),
    };
    let fidelity_color = match snap.fidelity {
        SourceFidelity::SessionRecord => theme.accent_cyan,
        SourceFidelity::Limited => theme.status_busy,
        SourceFidelity::ProcessLevelOnly => theme.text_dim,
    };
    let title = match (snap.title.trim(), snap.agent_label.trim()) {
        ("", "") => snap.pane_id.clone(),
        ("", label) => label.to_string(),
        (title, label) if label.is_empty() || title.eq_ignore_ascii_case(label) => {
            title.to_string()
        }
        (title, label) => format!("{title} · {label}"),
    };
    let surface = snap.surface;
    let pane_id = snap.pane_id.clone();
    let group_id = snap.group_id.clone();

    div()
        .id(SharedString::from(format!("agent-row-{}", snap.pane_id)))
        .flex()
        .items_center()
        .justify_between()
        .p(px(SPACE_MD))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if snap.status.needs_attention() {
            status_color
        } else {
            theme.border_subtle
        })
        .bg(theme.bg_pane_header)
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                let cb = Arc::clone(&this.on_jump);
                cb(surface, pane_id.clone(), group_id.clone(), window, cx);
            }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SPACE_SM))
                        .child(
                            div()
                                .w(px(STATUS_DOT_SIZE))
                                .h(px(STATUS_DOT_SIZE))
                                .rounded_full()
                                .bg(status_color),
                        )
                        .child(
                            div()
                                .text_size(px(FONT_SIZE_STATUS))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(title),
                        )
                        .child(count_pill(status_label.to_string(), status_color, theme))
                        .when(show_details, |el| {
                            el.child(count_pill(
                                snap.fidelity.label().to_string(),
                                fidelity_color,
                                theme,
                            ))
                        }),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_muted)
                        .child(if show_details {
                            format!(
                                "{}  ·  pid {}  ·  {}",
                                snap.workspace_name, snap.pid, snap.cwd
                            )
                        } else {
                            snap.workspace_name.clone()
                        }),
                ),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.accent_cyan)
                .child("Open →"),
        )
}

pub(crate) fn count_pill(text: String, color: gpui::Hsla, theme: &ThemeTokens) -> impl IntoElement {
    div()
        .px(px(SPACE_SM))
        .py(px(2.0))
        .rounded(px(RADIUS_CONTROL))
        .bg(theme.bg_overlay)
        .border_1()
        .border_color(color)
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(color)
        .child(text)
}

pub(crate) fn tool_btn(
    id: &'static str,
    label: &'static str,
    highlight: bool,
    theme: &ThemeTokens,
    handler: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(CONTROL_HEIGHT))
        .px(px(SPACE_MD))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if highlight {
            theme.border_focused
        } else {
            theme.border_subtle
        })
        .bg(if highlight {
            theme.bg_active_surface
        } else {
            theme.bg_overlay
        })
        .text_size(px(FONT_SIZE_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if highlight {
            theme.accent_cyan_bright
        } else {
            theme.text_primary
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(MouseButton::Left, handler)
        .child(label)
}
