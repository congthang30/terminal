use ct_core::pty::PaneId;
use ct_terminal_view::TerminalPaneView;
use gpui::{Context, Entity, MouseButton, SharedString, div, prelude::*, px};

use crate::theme::{RADIUS_CONTROL, ThemeTokens};
use crate::views::terminal_layout::compact_tab_title;
use crate::views::terminal_view::TerminalView;

pub struct TerminalSubTab {
    pub id: PaneId,
    pub title: String,
    pub cwd: String,
    pub terminal: Entity<TerminalPaneView>,
}

pub struct TerminalPaneGroup {
    pub id: String,
    pub tabs: Vec<TerminalSubTab>,
    pub active_tab_id: PaneId,
}

impl TerminalPaneGroup {
    pub fn active_tab(&self) -> Option<&TerminalSubTab> {
        self.tabs
            .iter()
            .find(|t| t.id == self.active_tab_id)
            .or_else(|| self.tabs.first())
    }
}

pub(crate) fn render_group_at(
    view: &TerminalView,
    idx: usize,
    cx: &mut Context<TerminalView>,
) -> gpui::AnyElement {
    let Some(group) = view.groups.get(idx) else {
        return div().into_any_element();
    };
    let is_focused = view.focused_group_id.as_deref() == Some(group.id.as_str());
    let group_id = group.id.clone();
    let theme = &view.theme;

    let mut tile = div()
        .id(SharedString::from(format!("term-group-{}", group.id)))
        .flex()
        .flex_col()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .bg(theme.bg_window)
        .border_1()
        .border_color(if is_focused {
            theme.border_focused
        } else {
            theme.border_unfocused
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                this.focus_group(&group_id, window, cx);
            }),
        );

    if is_focused {
        tile = tile.shadow(theme.focused_pane_shadow());
    }

    tile = tile.child(render_group_tabbar(
        group,
        is_focused,
        view.is_zoomed,
        view.groups.len() > 1,
        theme,
        cx,
    ));

    if let Some(active) = group.active_tab() {
        tile = tile.child(
            div()
                .flex_1()
                .w_full()
                .min_h_0()
                .overflow_hidden()
                .child(active.terminal.clone()),
        );
    }
    tile.into_any_element()
}

fn render_group_tabbar(
    group: &TerminalPaneGroup,
    is_focused: bool,
    is_zoomed: bool,
    can_close_group: bool,
    theme: &ThemeTokens,
    cx: &mut Context<TerminalView>,
) -> impl IntoElement {
    let mut tabs_row = div()
        .flex()
        .flex_1()
        .items_center()
        .gap(px(4.0))
        .min_w_0()
        .overflow_hidden();

    for tab in &group.tabs {
        tabs_row = tabs_row.child(render_subtab_chip(
            &group.id,
            tab,
            tab.id == group.active_tab_id,
            group.tabs.len() > 1,
            theme,
            cx,
        ));
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .h(px(30.0))
        .px(px(8.0))
        .gap(px(8.0))
        .bg(theme.bg_pane_header)
        .border_b_1()
        .border_color(if is_focused {
            theme.border_focused
        } else {
            theme.border_subtle
        })
        .child(tabs_row)
        .child(render_group_controls(
            &group.id,
            is_focused,
            is_zoomed,
            can_close_group,
            theme,
            cx,
        ))
}

fn render_subtab_chip(
    group_id: &str,
    tab: &TerminalSubTab,
    active: bool,
    show_close: bool,
    theme: &ThemeTokens,
    cx: &mut Context<TerminalView>,
) -> impl IntoElement {
    let gid = group_id.to_string();
    let tid = tab.id.clone();
    let gid_close = group_id.to_string();
    let tid_close = tab.id.clone();

    let mut chip = div()
        .id(SharedString::from(format!("subtab-{}", tab.id.as_str())))
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(22.0))
        .px(px(8.0))
        .rounded(px(RADIUS_CONTROL))
        .cursor_pointer()
        .text_xs()
        .bg(if active {
            theme.bg_active_surface
        } else {
            theme.bg_pane_header
        })
        .border_1()
        .border_color(if active {
            theme.border_cyan
        } else {
            theme.border_subtle
        })
        .text_color(if active {
            theme.text_primary
        } else {
            theme.text_muted
        })
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, window, cx| {
                cx.stop_propagation();
                this.select_tab(&gid, &tid, window, cx);
            }),
        )
        .child(
            div()
                .max_w(px(180.0))
                .overflow_hidden()
                .whitespace_nowrap()
                .child(compact_tab_title(&tab.title)),
        );

    if show_close {
        chip = chip.child(
            div()
                .id(SharedString::from(format!("subtab-x-{}", tab.id.as_str())))
                .px(px(2.0))
                .text_color(theme.text_dim)
                .hover(|s| s.text_color(theme.status_error))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_tab(&gid_close, &tid_close, window, cx);
                    }),
                )
                .child("×"),
        );
    }
    chip
}

fn render_group_controls(
    group_id: &str,
    is_focused: bool,
    is_zoomed: bool,
    can_close_group: bool,
    theme: &ThemeTokens,
    cx: &mut Context<TerminalView>,
) -> impl IntoElement {
    let gid_add = group_id.to_string();
    let gid_zoom = group_id.to_string();
    let gid_close = group_id.to_string();

    let mut controls = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .flex_shrink_0()
        .child(
            div()
                .id(SharedString::from(format!("subtab-add-{group_id}")))
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(RADIUS_CONTROL))
                .cursor_pointer()
                .text_xs()
                .text_color(theme.accent_cyan)
                .hover(|s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.add_tab_in_group(&gid_add, window, cx);
                    }),
                )
                .child("+"),
        )
        .child(
            div()
                .id(SharedString::from(format!("tgroup-zoom-{group_id}")))
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(RADIUS_CONTROL))
                .cursor_pointer()
                .text_xs()
                .text_color(theme.text_muted)
                .hover(|s| s.text_color(theme.text_primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.focus_group(&gid_zoom, window, cx);
                        this.toggle_zoom(window, cx);
                    }),
                )
                .child(if is_zoomed && is_focused {
                    "⤡"
                } else {
                    "⤢"
                }),
        );

    if can_close_group {
        controls = controls.child(
            div()
                .id(SharedString::from(format!("tgroup-x-{group_id}")))
                .px(px(6.0))
                .py(px(2.0))
                .rounded(px(RADIUS_CONTROL))
                .cursor_pointer()
                .text_xs()
                .text_color(theme.text_dim)
                .hover(|s| s.text_color(theme.status_error))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.close_group(&gid_close, window, cx);
                    }),
                )
                .child("×"),
        );
    }
    controls
}
