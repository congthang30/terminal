use crate::theme::ui_px as px;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::app::CtTerminalApp;
use crate::nav::NavTabId;
use crate::theme::{
    FONT_SIZE_SMALL, RADIUS_CONTROL, RADIUS_PANEL, SIDEBAR_RAIL_WIDTH, SPACE_MD, SPACE_SM,
    SPACE_XS, ThemeTokens,
};
use crate::workspace_picker::render_add_workspace_row;

pub fn render_sidebar_rail(
    app: &CtTerminalApp,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let theme = &app.theme;
    let home_panes: Vec<(ct_core::pty::PaneId, String)> = app
        .home_view
        .read(cx)
        .panes
        .iter()
        .map(|p| {
            let title = if p.title.trim().is_empty() {
                "Shell".to_string()
            } else {
                p.title.clone()
            };
            (p.id.clone(), title)
        })
        .collect();

    div()
        .id("workspace-sidebar-rail")
        .flex()
        .flex_col()
        .w(px(SIDEBAR_RAIL_WIDTH))
        .min_w(px(SIDEBAR_RAIL_WIDTH))
        .h_full()
        .mr(px(SPACE_XS))
        .rounded(px(RADIUS_PANEL))
        .border_1()
        .border_color(theme.border_unfocused)
        .bg(theme.bg_sidebar)
        .overflow_y_scroll()
        .p(px(SPACE_SM))
        .gap(px(SPACE_MD))
        .child(render_workspaces_section(app, theme, cx))
        .child(render_live_panes_section(&home_panes, theme, cx))
        .child(render_quick_tools_section(app.active_tab, theme, cx))
}

fn render_workspaces_section(
    app: &CtTerminalApp,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement + use<> {
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(section_heading("WORKSPACES", theme));
    for (idx, ws) in app.config.workspaces.iter().enumerate() {
        let is_active = ws.name == app.profile_name && ws.root_path == app.workspace_root;
        let is_cached = !is_active && app.is_workspace_cached(ws);
        let ws_switch = ws.clone();
        section = section.child(
            div()
                .id(SharedString::from(format!("rail-ws-{idx}")))
                .flex()
                .items_center()
                .justify_between()
                .px(px(SPACE_SM))
                .py(px(5.0))
                .rounded(px(RADIUS_CONTROL))
                .bg(if is_active {
                    theme.bg_active_surface
                } else {
                    gpui::transparent_black()
                })
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(if is_active {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                })
                .text_color(if is_active {
                    theme.text_primary
                } else {
                    theme.text_muted
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_hover).text_color(theme.text_primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.switch_workspace(ws_switch.clone(), window, cx);
                    }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(ws.name.clone()),
                )
                .when(is_cached, |el| {
                    el.child(
                        div()
                            .text_size(px(10.0))
                            .text_color(theme.text_dim)
                            .child("live"),
                    )
                }),
        );
    }
    section.child(render_add_workspace_row(theme, cx))
}

fn render_live_panes_section(
    panes: &[(ct_core::pty::PaneId, String)],
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement + use<> {
    let mut section = div().flex().flex_col().gap(px(2.0)).child(section_heading(
        &format!("LIVE PANES ({})", panes.len()),
        theme,
    ));
    if panes.is_empty() {
        return section.child(
            div()
                .px(px(SPACE_SM))
                .py(px(SPACE_XS))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No active Home panes"),
        );
    }
    for (idx, (pid, title)) in panes.iter().enumerate() {
        let target_pid = pid.clone();
        section = section.child(
            div()
                .id(SharedString::from(format!("rail-pane-{idx}")))
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .px(px(SPACE_SM))
                .py(px(5.0))
                .rounded(px(RADIUS_CONTROL))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_primary)
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.select_tab(NavTabId::Home, window, cx);
                        this.home_view
                            .update(cx, |h, cx| h.focus_pane_by_id(&target_pid, window, cx));
                    }),
                )
                .child(
                    div()
                        .w(px(6.0))
                        .h(px(6.0))
                        .rounded_full()
                        .bg(theme.status_ready),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(title.clone()),
                ),
        );
    }
    section
}

fn render_quick_tools_section(
    active: NavTabId,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement + use<> {
    let mut section = div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(section_heading("TOOLS", theme));
    for (tab, label) in [
        (NavTabId::Agents, "9 · Agents & Context"),
        (NavTabId::Review, "8 · Review"),
        (NavTabId::Git, "3 · Git"),
        (NavTabId::Menu, "0 · Settings"),
    ] {
        let is_active = active == tab;
        section = section.child(
            div()
                .id(SharedString::from(format!("rail-tool-{tab:?}")))
                .px(px(SPACE_SM))
                .py(px(5.0))
                .rounded(px(RADIUS_CONTROL))
                .bg(if is_active {
                    theme.bg_active_surface
                } else {
                    gpui::transparent_black()
                })
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(if is_active {
                    theme.text_primary
                } else {
                    theme.text_muted
                })
                .cursor_pointer()
                .hover(|s| s.bg(theme.bg_hover).text_color(theme.text_primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.select_tab(tab, window, cx);
                    }),
                )
                .child(label),
        );
    }
    section
}

fn section_heading(label: &str, theme: &ThemeTokens) -> impl IntoElement {
    div()
        .px(px(SPACE_SM))
        .py(px(2.0))
        .text_size(px(10.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_dim)
        .child(label.to_string())
}
