use crate::theme::ui_px as px;
use ct_core::layout::LayoutPreset;
use ct_core::views::agents::AgentCliPreset;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*, svg};

use crate::app::CtTerminalApp;
use crate::assets::pane_icon_asset;
use crate::nav::{ActivePopover, render_nav_overflow_popover};
use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, ICON_MD, POPOVER_MIN_WIDTH, RADIUS_CONTROL, RADIUS_PANEL,
    SPACE_MD, SPACE_SM, SPACE_XS, TOPBAR_HEIGHT,
};
use crate::workspace_picker::render_add_workspace_row;

pub fn render_active_popover(
    app: &CtTerminalApp,
    cx: &mut Context<CtTerminalApp>,
) -> Option<gpui::AnyElement> {
    match app.active_popover {
        ActivePopover::None => None,
        ActivePopover::Profile => Some(render_profile_popover(app, cx).into_any_element()),
        ActivePopover::Layout => Some(render_layout_popover(app, cx).into_any_element()),
        ActivePopover::AgentPicker => Some(render_agent_popover(app, cx).into_any_element()),
        ActivePopover::NavOverflow => Some(render_nav_overflow_popover(app, cx).into_any_element()),
    }
}

fn popover_surface(
    id: &'static str,
    theme: &crate::theme::ThemeTokens,
) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .absolute()
        .top(px(TOPBAR_HEIGHT + 2.0))
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .p(px(SPACE_SM))
        .rounded(px(RADIUS_PANEL))
        .bg(theme.bg_overlay)
        .border_1()
        .border_color(theme.border_cyan)
        .shadow(theme.popover_shadow())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

fn render_profile_popover(
    app: &CtTerminalApp,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let theme = &app.theme;
    let mut list = popover_surface("profile-popover", theme)
        .left(px(SPACE_MD))
        .min_w(px(POPOVER_MIN_WIDTH + 80.0));

    for (idx, ws) in app.config.workspaces.iter().enumerate() {
        let is_active = ws.name == app.profile_name && ws.root_path == app.workspace_root;
        let is_cached = !is_active && app.is_workspace_cached(ws);
        let ws_switch = ws.clone();
        let ws_unload = ws.clone();
        let mut row = div()
            .id(SharedString::from(format!("ws-item-{idx}")))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(SPACE_MD))
            .px(px(SPACE_MD))
            .py(px(SPACE_SM))
            .rounded(px(RADIUS_CONTROL))
            .cursor_pointer()
            .text_size(px(FONT_SIZE_STATUS))
            .bg(if is_active {
                theme.bg_active_surface
            } else {
                gpui::transparent_black()
            })
            .text_color(if is_active {
                theme.accent_cyan_bright
            } else {
                theme.text_primary
            })
            .hover(|s| s.bg(theme.bg_hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.switch_workspace(ws_switch.clone(), window, cx);
                }),
            )
            .child(format!("{} — {}", ws.name, ws.root_path));
        if is_cached {
            row = row.child(
                div()
                    .id(SharedString::from(format!("ws-unload-{idx}")))
                    .px(px(SPACE_SM))
                    .py(px(2.0))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(theme.border_subtle)
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(theme.text_dim)
                    .hover(|s| {
                        s.bg(theme.bg_danger_surface)
                            .border_color(theme.status_error)
                            .text_color(theme.status_error)
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.unload_workspace(&ws_unload, cx);
                        }),
                    )
                    .child("Unload"),
            );
        }
        list = list.child(row);
    }
    if app.cached_workspaces.len() > 1 {
        let count = app.cached_workspaces.len();
        list = list.child(
            div()
                .id("ws-unload-all")
                .mt(px(SPACE_XS))
                .px(px(SPACE_MD))
                .py(px(SPACE_XS))
                .rounded(px(RADIUS_CONTROL))
                .border_t_1()
                .border_color(theme.border_subtle)
                .cursor_pointer()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .hover(|s| s.bg(theme.bg_danger_surface).text_color(theme.status_error))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.unload_all_cached_workspaces(cx);
                    }),
                )
                .child(format!("Unload all background ({count})")),
        );
    }
    list.child(render_add_workspace_row(theme, cx))
}

fn render_layout_popover(app: &CtTerminalApp, cx: &mut Context<CtTerminalApp>) -> impl IntoElement {
    let theme = &app.theme;
    let active_preset = app.active_layout_preset(cx);
    let presets = [
        LayoutPreset::Columns,
        LayoutPreset::Grid2x2,
        LayoutPreset::MainStack,
        LayoutPreset::Single,
    ];
    let mut list = popover_surface("layout-popover", theme)
        .right(px(64.0))
        .min_w(px(POPOVER_MIN_WIDTH));

    for preset in presets {
        let is_active = preset == active_preset;
        let row = div()
            .id(SharedString::from(format!("preset-{}", preset.as_str())))
            .px(px(SPACE_MD))
            .py(px(SPACE_SM))
            .rounded(px(RADIUS_CONTROL))
            .cursor_pointer()
            .text_size(px(FONT_SIZE_STATUS))
            .bg(if is_active {
                theme.bg_active_surface
            } else {
                gpui::transparent_black()
            })
            .text_color(if is_active {
                theme.accent_cyan_bright
            } else {
                theme.text_primary
            })
            .hover(|s| s.bg(theme.bg_hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.apply_layout_preset(preset, window, cx);
                }),
            )
            .child(preset.label());
        list = list.child(row);
    }
    list
}

fn render_agent_popover(app: &CtTerminalApp, cx: &mut Context<CtTerminalApp>) -> impl IntoElement {
    let theme = &app.theme;
    let mut list = popover_surface("agent-popover", theme)
        .right(px(96.0))
        .w(px(280.0))
        .child(
            div()
                .px(px(SPACE_SM))
                .py(px(SPACE_XS))
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.accent_cyan)
                .child("Launch AI Agent CLI"),
        );

    for preset in &app.agent_presets {
        list = list.child(render_agent_row(preset, app, cx));
    }
    list
}

fn render_agent_row(
    preset: &AgentCliPreset,
    app: &CtTerminalApp,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let theme = &app.theme;
    let cloned = preset.clone();
    let cmd_label = if preset.command.is_empty() {
        "$SHELL"
    } else {
        preset.command.as_str()
    };
    let badge_text = if preset.is_installed {
        "Ready"
    } else {
        "Missing"
    };
    let badge_color = if preset.is_installed {
        theme.accent_cyan
    } else {
        theme.text_dim
    };

    let mut row = div()
        .id(SharedString::from(format!("agent-{}", preset.id)))
        .flex()
        .items_center()
        .gap(px(SPACE_SM))
        .px(px(SPACE_SM))
        .py(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.launch_agent_pane(&cloned, window, cx);
            }),
        );

    if let Some(icon_path) = pane_icon_asset(&preset.icon) {
        row = row.child(
            svg()
                .path(icon_path)
                .size(px(ICON_MD))
                .text_color(theme.accent_cyan)
                .flex_shrink_0(),
        );
    }

    row.child(
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .text_size(px(FONT_SIZE_STATUS))
                    .text_color(theme.text_primary)
                    .child(preset.name.clone()),
            )
            .child(
                div()
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(theme.text_dim)
                    .child(cmd_label.to_string()),
            ),
    )
    .child(
        div()
            .text_size(px(FONT_SIZE_SMALL))
            .text_color(badge_color)
            .child(badge_text),
    )
}
