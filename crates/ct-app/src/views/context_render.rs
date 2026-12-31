use gpui::{Context, MouseButton, SharedString, div, prelude::*, px};

use crate::theme::{FONT_SIZE_SMALL, RADIUS_CONTROL, SPACE_LG, SPACE_SM, ThemeTokens};
use crate::views::context_advanced_render::render_advanced_panel;
use crate::views::context_runtime_detail::render_disabled_state;
use crate::views::context_runtime_render::{
    render_conversations_panel, render_inspector_panel, render_sync_health_panel,
};
use crate::views::context_view::{
    AdvancedSubPanel, ContextPanelView, ContextSubPanel, ContextTogglePhase,
};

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
        ContextSubPanel::Conversations => {
            render_conversations_panel(view, theme, cx).into_any_element()
        }
        ContextSubPanel::Inspector => render_inspector_panel(view, theme, cx).into_any_element(),
        ContextSubPanel::SyncHealth => render_sync_health_panel(view, theme, cx).into_any_element(),
        ContextSubPanel::Advanced => render_advanced_panel(view, theme, cx).into_any_element(),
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
            if matches!(
                tab,
                ContextSubPanel::Conversations
                    | ContextSubPanel::Inspector
                    | ContextSubPanel::SyncHealth
            ) {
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
    let conv_label = format!("Conversations ({})", view.runtime_state.conversations.len());
    let mut actions = div().flex().items_center().gap(px(SPACE_SM));
    if view.sub_panel == ContextSubPanel::Advanced
        && view.advanced_tab == AdvancedSubPanel::Documents
    {
        actions = actions
            .child(ctx_btn(
                "ctx-pull-sel",
                "Share Selection",
                false,
                theme,
                cx.listener(|this, _, _, cx| this.pull_selection_into_share(cx)),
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
                "Rebuild Entry Index",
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
            ));
    }
    actions = actions
        .child(ctx_btn(
            "ctx-refresh",
            if view.is_loading || view.runtime_state.is_loading {
                "Loading..."
            } else {
                "Refresh"
            },
            false,
            theme,
            cx.listener(|this, _, _, cx| {
                this.refresh_workspace_async(cx);
                this.refresh_runtime_panel_async(cx);
            }),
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
        ));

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
                    "ctx-tab-conv",
                    conv_label,
                    ContextSubPanel::Conversations,
                    view,
                    theme,
                    cx,
                ))
                .child(tab_btn(
                    "ctx-tab-inspect",
                    "Context Inspector".into(),
                    ContextSubPanel::Inspector,
                    view,
                    theme,
                    cx,
                ))
                .child(tab_btn(
                    "ctx-tab-health",
                    "Sync & Health".into(),
                    ContextSubPanel::SyncHealth,
                    view,
                    theme,
                    cx,
                ))
                .child(tab_btn(
                    "ctx-tab-adv",
                    "Advanced".into(),
                    ContextSubPanel::Advanced,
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
        .child(actions)
}
