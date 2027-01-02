use crate::theme::ui_px as px;
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::app::CtTerminalApp;
use crate::theme::{
    COMPACT_NAV_BREAKPOINT, FONT_SIZE_SMALL, FONT_SIZE_STATUS, FONT_SIZE_TAB, GAP_TABS,
    POPOVER_MIN_WIDTH, RADIUS_CONTROL, RADIUS_PANEL, SPACE_MD, SPACE_SM, SPACE_XS, TOPBAR_HEIGHT,
    ThemeTokens,
};

const COMPACT_VISIBLE_TABS: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavTabId {
    Home,
    Files,
    Git,
    Terminal,
    Tasks,
    Docker,
    Ports,
    Review,
    Agents,
    Menu,
}

#[derive(Debug, Clone, Copy)]
pub struct NavTabSpec {
    pub digit: &'static str,
    pub id: NavTabId,
    pub label: &'static str,
}

pub const NAV_TABS: [NavTabSpec; 10] = [
    NavTabSpec {
        digit: "1",
        id: NavTabId::Home,
        label: "Home",
    },
    NavTabSpec {
        digit: "2",
        id: NavTabId::Files,
        label: "Files",
    },
    NavTabSpec {
        digit: "3",
        id: NavTabId::Git,
        label: "Git",
    },
    NavTabSpec {
        digit: "4",
        id: NavTabId::Terminal,
        label: "Terminal",
    },
    NavTabSpec {
        digit: "5",
        id: NavTabId::Tasks,
        label: "Tasks",
    },
    NavTabSpec {
        digit: "6",
        id: NavTabId::Docker,
        label: "Docker",
    },
    NavTabSpec {
        digit: "7",
        id: NavTabId::Ports,
        label: "Ports",
    },
    NavTabSpec {
        digit: "8",
        id: NavTabId::Review,
        label: "Review",
    },
    NavTabSpec {
        digit: "9",
        id: NavTabId::Agents,
        label: "Agents",
    },
    NavTabSpec {
        digit: "0",
        id: NavTabId::Menu,
        label: "Settings",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePopover {
    None,
    Profile,
    Layout,
    AgentPicker,
    NavOverflow,
}

pub fn format_spaced_title(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed
        .split_whitespace()
        .map(|word| {
            word.chars()
                .map(|c| c.to_uppercase().to_string())
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("   ")
}

pub fn render_nav_strip(
    app: &CtTerminalApp,
    viewport_width: f32,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement + use<> {
    let is_compact = viewport_width < COMPACT_NAV_BREAKPOINT;
    let visible_tabs: Vec<NavTabSpec> = if !is_compact {
        NAV_TABS.to_vec()
    } else {
        let mut tabs: Vec<NavTabSpec> = NAV_TABS[..COMPACT_VISIBLE_TABS].to_vec();
        if !tabs.iter().any(|t| t.id == app.active_tab)
            && let Some(active) = NAV_TABS.iter().find(|t| t.id == app.active_tab)
        {
            tabs.push(*active);
        }
        tabs
    };

    let mut row = div()
        .flex()
        .items_center()
        .gap(px(GAP_TABS))
        .flex_1()
        .min_w_0()
        .overflow_hidden();

    for tab in visible_tabs {
        let is_active = app.active_tab == tab.id;
        let tab_id = tab.id;
        row = row.child(
            div()
                .id(SharedString::from(format!("nav-tab-{}", tab.digit)))
                .px(px(SPACE_XS))
                .py(px(3.0))
                .rounded(px(RADIUS_CONTROL))
                .cursor_pointer()
                .whitespace_nowrap()
                .text_size(px(FONT_SIZE_TAB))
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
                .hover(|s| s.bg(theme.bg_hover).text_color(theme.text_primary))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.select_tab(tab_id, window, cx);
                    }),
                )
                .child(format!("{} · {}", tab.digit, tab.label)),
        );
    }

    if is_compact {
        let overflow_open = app.active_popover == ActivePopover::NavOverflow;
        row = row.child(
            div()
                .id("nav-overflow-trigger")
                .px(px(8.0))
                .py(px(4.0))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(if overflow_open {
                    theme.border_focused
                } else {
                    theme.border_subtle
                })
                .bg(if overflow_open {
                    theme.bg_active_surface
                } else {
                    theme.bg_overlay
                })
                .cursor_pointer()
                .whitespace_nowrap()
                .text_size(px(FONT_SIZE_TAB))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .hover(|s| s.bg(theme.bg_hover))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| {
                        cx.stop_propagation();
                        this.toggle_nav_overflow_popover(cx);
                    }),
                )
                .child("More ▾"),
        );
    }
    row
}

pub fn render_nav_overflow_popover(
    app: &CtTerminalApp,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    let theme = &app.theme;
    let mut list = div()
        .id("nav-overflow-popover")
        .absolute()
        .top(px(TOPBAR_HEIGHT + 2.0))
        .right(px(120.0))
        .min_w(px(POPOVER_MIN_WIDTH))
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .p(px(SPACE_SM))
        .rounded(px(RADIUS_PANEL))
        .bg(theme.bg_overlay)
        .border_1()
        .border_color(theme.border_cyan)
        .shadow(theme.popover_shadow())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    for tab in NAV_TABS {
        let is_active = app.active_tab == tab.id;
        let tab_id = tab.id;
        list = list.child(
            div()
                .id(SharedString::from(format!("overflow-tab-{}", tab.digit)))
                .flex()
                .items_center()
                .justify_between()
                .px(px(SPACE_MD))
                .py(px(6.0))
                .rounded(px(RADIUS_CONTROL))
                .bg(if is_active {
                    theme.bg_active_surface
                } else {
                    gpui::transparent_black()
                })
                .text_size(px(FONT_SIZE_STATUS))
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
                        this.select_tab(tab_id, window, cx);
                    }),
                )
                .child(format!("{} · {}", tab.digit, tab.label))
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_dim)
                        .child(format!("Alt+{}", tab.digit)),
                ),
        );
    }
    list
}
