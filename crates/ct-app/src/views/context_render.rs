use gpui::{Context, MouseButton, SharedString, div, prelude::*, px};

use crate::theme::{FONT_SIZE_SMALL, RADIUS_CONTROL, SPACE_LG, SPACE_SM, ThemeTokens};
use crate::views::context_access_panel::render_access_panel;
use crate::views::context_inbox_render::render_inbox_panel;
use crate::views::context_panels::render_preview_pane;
use crate::views::context_runtime_detail::render_disabled_state;
use crate::views::context_runtime_render::render_runtime_panel;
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
        ContextSubPanel::Runtime => render_runtime_panel(view, theme, cx).into_any_element(),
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

pub(crate) fn render_notice_bar(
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

fn tab_btn(
    id: &'static str,
    label: String,
    tab: ContextSubPanel,
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> gpui::AnyElement {
    ctx_btn(
        id,
        label,
        view.sub_panel == tab,
        theme,
        cx.listener(move |this, _, _, cx| {
            this.sub_panel = tab;
            if tab == ContextSubPanel::Runtime {
                this.refresh_runtime_panel_async(cx);
            }
            cx.notify();
        }),
    )
    .into_any_element()
}

fn render_context_toolbar(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let access_label = if view.pending_pairs.is_empty() {
        format!("Access ({})", view.grants.len())
    } else {
        format!(
            "Access ({} · {} pending)",
            view.grants.len(),
            view.pending_pairs.len()
        )
    };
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
                .child(tab_btn(
                    "ctx-tab-timeline",
                    "Timeline".into(),
                    ContextSubPanel::Timeline,
                    view,
                    theme,
                    cx,
                ))
                .child(tab_btn(
                    "ctx-tab-share",
                    "Manual Share".into(),
                    ContextSubPanel::ManualShare,
                    view,
                    theme,
                    cx,
                ))
                .child(tab_btn(
                    "ctx-tab-access",
                    access_label,
                    ContextSubPanel::Access,
                    view,
                    theme,
                    cx,
                ))
                .child(tab_btn(
                    "ctx-tab-inbox",
                    format!("Inbox ({})", view.tasks.len()),
                    ContextSubPanel::Inbox,
                    view,
                    theme,
                    cx,
                ))
                .child(tab_btn(
                    "ctx-tab-runtime",
                    "Runtime".into(),
                    ContextSubPanel::Runtime,
                    view,
                    theme,
                    cx,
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
