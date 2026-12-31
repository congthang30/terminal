use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens,
};
use crate::views::context_access_panel::render_access_panel;
use crate::views::context_inbox_render::render_inbox_panel;
use crate::views::context_panels::render_preview_pane;
use crate::views::context_threads_render::{render_manual_share_panel, render_threads_sidebar};
use crate::views::context_timeline::render_entries_column;
use crate::views::context_view::{ContextPanelView, ContextSubPanel, ContextTogglePhase};

pub(crate) fn ctx_btn(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    active: bool,
    theme: &ThemeTokens,
    on_click: impl Fn(&gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id.into())
        .px(px(SPACE_SM))
        .py(px(4.0))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if active {
            theme.border_focused
        } else {
            theme.border_subtle
        })
        .bg(if active {
            theme.bg_hover
        } else {
            theme.bg_overlay
        })
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(if active {
            theme.text_primary
        } else {
            theme.text_muted
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(MouseButton::Left, on_click)
        .child(label.into())
}

pub(crate) fn render_context_panel(
    view: &ContextPanelView,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement {
    let theme = &view.theme;
    if !view.is_enabled {
        return render_disabled_state(view, theme, cx).into_any_element();
    }
    let toolbar = render_context_toolbar(view, theme, cx);
    let body = match view.sub_panel {
        ContextSubPanel::Timeline => render_timeline_split(view, theme, cx).into_any_element(),
        ContextSubPanel::ManualShare => {
            render_manual_share_panel(view, theme, cx).into_any_element()
        }
        ContextSubPanel::Access => render_access_panel(view, theme, cx).into_any_element(),
        ContextSubPanel::Inbox => render_inbox_panel(view, theme, cx).into_any_element(),
    };
    let mut root = div()
        .flex()
        .flex_col()
        .flex_1()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .child(toolbar);
    if let Some(err) = &view.error_notice {
        root = root.child(render_notice_bar(err, theme.status_error, theme));
    } else if let Some(info) = &view.status_notice {
        root = root.child(render_notice_bar(info, theme.status_ready, theme));
    }
    root.child(body).into_any_element()
}

fn render_disabled_state(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let btn_label = match view.toggle_phase {
        ContextTogglePhase::Enabling => "Enabling...",
        ContextTogglePhase::Failed => "Retry Enable Shared Context",
        _ => "Enable Shared Context for This Workspace",
    };
    let title = div()
        .text_size(px(FONT_SIZE_STATUS))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child(format!(
            "Shared Context is disabled for '{}'",
            view.workspace_name
        ));
    let sub = div()
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(theme.text_muted)
        .child("SQLite stays unopened until enabled. No PTY injection or auto-capture.");
    let mut box_el = div()
        .flex()
        .flex_col()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(SPACE_MD))
        .p(px(SPACE_LG))
        .child(title)
        .child(sub);
    if let Some(err) = &view.error_notice {
        box_el = box_el.child(render_notice_bar(err, theme.status_error, theme));
    } else if let Some(info) = &view.status_notice {
        box_el = box_el.child(render_notice_bar(info, theme.status_ready, theme));
    }
    box_el.child(ctx_btn(
        "ctx-enable-btn",
        btn_label,
        true,
        theme,
        cx.listener(|this, _, _, cx| this.toggle_enabled(cx)),
    ))
}

fn render_notice_bar(
    msg: &str,
    color: gpui::Hsla,
    theme: &ThemeTokens,
) -> impl IntoElement + use<> {
    div()
        .px(px(SPACE_LG))
        .py(px(4.0))
        .border_b_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_overlay)
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(color)
        .child(msg.to_string())
}

fn render_context_toolbar(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(SPACE_SM))
        .px(px(SPACE_LG))
        .py(px(SPACE_SM))
        .border_b_1()
        .border_color(theme.border_subtle)
        .bg(theme.bg_pane_header)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(ctx_btn(
                    "ctx-tab-timeline",
                    "Timeline",
                    view.sub_panel == ContextSubPanel::Timeline,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.sub_panel = ContextSubPanel::Timeline;
                        cx.notify();
                    }),
                ))
                .child(ctx_btn(
                    "ctx-tab-share",
                    "Manual Share",
                    view.sub_panel == ContextSubPanel::ManualShare,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.sub_panel = ContextSubPanel::ManualShare;
                        cx.notify();
                    }),
                ))
                .child(ctx_btn(
                    "ctx-tab-access",
                    if view.pending_pairs.is_empty() {
                        format!("Access ({})", view.grants.len())
                    } else {
                        format!(
                            "Access ({} · {} pending)",
                            view.grants.len(),
                            view.pending_pairs.len()
                        )
                    },
                    view.sub_panel == ContextSubPanel::Access,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.sub_panel = ContextSubPanel::Access;
                        cx.notify();
                    }),
                ))
                .child(ctx_btn(
                    "ctx-tab-inbox",
                    format!("Inbox ({})", view.tasks.len()),
                    view.sub_panel == ContextSubPanel::Inbox,
                    theme,
                    cx.listener(|this, _, _, cx| {
                        this.sub_panel = ContextSubPanel::Inbox;
                        cx.notify();
                    }),
                ))
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_dim)
                        .child(format!("rev {}", view.current_revision)),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(ctx_btn(
                    "ctx-pull-sel",
                    "Share Selection",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.pull_selection_into_share(cx)),
                ))
                .child(ctx_btn(
                    "ctx-git-snap",
                    "Git Snapshot",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.capture_git_evidence_snapshot(cx)),
                ))
                .child(ctx_btn(
                    "ctx-l1-summary",
                    "L1 Summary",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.load_thread_summary_async(cx)),
                ))
                .child(ctx_btn(
                    "ctx-rebuild-fts",
                    "Rebuild Index",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.rebuild_search_index_async(cx)),
                ))
                .child(ctx_btn(
                    "ctx-export-md",
                    "Export MD",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.export_selected_thread_markdown(cx)),
                ))
                .child(ctx_btn(
                    "ctx-refresh",
                    if view.is_loading {
                        "Loading..."
                    } else {
                        "Refresh"
                    },
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.refresh_workspace_async(cx)),
                ))
                .child(ctx_btn(
                    "ctx-disable",
                    match view.toggle_phase {
                        ContextTogglePhase::Disabling => "Disabling...",
                        ContextTogglePhase::Failed => "Retry Disable",
                        _ => "Disable",
                    },
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.toggle_enabled(cx)),
                )),
        )
}

fn render_timeline_split(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
        .child(render_threads_sidebar(view, theme, cx))
        .child(render_entries_column(view, theme, cx))
        .child(render_preview_pane(view, theme, cx))
}
