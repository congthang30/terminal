use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens,
};
use crate::views::context_render::ctx_btn;
use crate::views::context_runtime_detail::{
    render_agent_selector_row, render_budget_selector, render_inspector_col, scope_label,
};
use crate::views::context_runtime_state::{format_health_summary, format_storage_kb};
use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

pub(crate) fn render_conversations_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p(px(SPACE_MD))
        .gap(px(SPACE_SM))
        .overflow_hidden()
        .child(render_agent_selector_row(
            view,
            "rt-conv-agent",
            "View as",
            theme,
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .gap(px(SPACE_MD))
                .overflow_hidden()
                .child(render_conversations_col(view, theme, cx))
                .child(render_inspector_col(view, theme)),
        )
}

pub(crate) fn render_inspector_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let rs = &view.runtime_state;
    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .child(div().w(px(280.0)).child(view.search_input.clone()))
        .child(render_budget_selector(rs.budget_preset, theme, cx))
        .when(rs.selected_inspect_agent_id.is_some(), |el| {
            el.child(ctx_btn(
                "rt-inspect",
                "Show preview",
                true,
                theme,
                cx.listener(|this, _, _, cx| this.inspect_compiled_context_async(cx)),
            ))
        });

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p(px(SPACE_MD))
        .gap(px(SPACE_SM))
        .overflow_hidden()
        .child(render_agent_selector_row(
            view,
            "rt-agent",
            "Preview for",
            theme,
            cx,
        ))
        .child(controls)
        .child(render_inspector_col(view, theme))
}

pub(crate) fn render_sync_health_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let rs = &view.runtime_state;
    let health_line = rs.health.as_ref().map_or_else(
        || "Select Refresh to check sync and storage.".to_string(),
        |h| {
            format!(
                "{} · {}",
                format_health_summary(h),
                format_storage_kb(h.storage_bytes)
            )
        },
    );
    let sync_line = rs.format_sync_status_line();

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .items_start()
        .p(px(SPACE_LG))
        .gap(px(SPACE_MD))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Conversation sync"),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(if rs.last_sync_error.is_some() {
                    theme.status_error
                } else {
                    theme.status_ready
                })
                .child(sync_line),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(health_line),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(SPACE_SM))
                .child(ctx_btn(
                    "ctx-rebuild-fts",
                    "Rebuild document index",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.rebuild_search_index_async(cx)),
                ))
                .child(ctx_btn(
                    "rt-rebuild-conv-fts",
                    "Rebuild conversation index",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.rebuild_conversation_index_async(cx)),
                )),
        )
        .child(ctx_btn(
            "ctx-disable",
            match view.toggle_phase {
                ContextTogglePhase::Disabling => "Disabling...",
                ContextTogglePhase::Failed => "Retry turning off sharing",
                _ => "Turn off Shared Context",
            },
            false,
            theme,
            cx.listener(|this, _, _, cx| this.toggle_enabled(cx)),
        ))
}

fn render_conversations_col(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let rs = &view.runtime_state;
    let mut list = div()
        .id("rt-conv-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap(px(4.0))
        .overflow_y_scroll();

    if rs.selected_inspect_agent_id.is_none() {
        let msg = if rs.agents.is_empty() {
            "Conversations will appear here after your first sync."
        } else {
            "Choose an agent above to see the conversations it can access."
        };
        list = list.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(msg),
        );
    } else if rs.conversations.is_empty() {
        list = list.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("This agent has no conversations to show yet."),
        );
    } else {
        for c in &rs.conversations {
            let is_sel = rs.selected_conversation_id.as_ref() == Some(&c.conversation_id);
            let cid = c.conversation_id.clone();
            list = list.child(
                div()
                    .id(format!("rt-conv-{}", c.conversation_id.as_str()))
                    .p(px(SPACE_SM))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(if is_sel {
                        theme.border_focused
                    } else {
                        theme.border_subtle
                    })
                    .bg(if is_sel {
                        theme.bg_hover
                    } else {
                        theme.bg_overlay
                    })
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.load_conversation_messages_async(cid.clone(), cx);
                        }),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(format!(
                                "{} ({})",
                                c.owner_display_name,
                                c.provider_id.as_str()
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_muted)
                            .child(format!(
                                "{} messages · {}",
                                c.message_count,
                                scope_label(c.sharing_scope)
                            )),
                    ),
            );
        }
    }

    let header = div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(format!("Conversations ({})", rs.conversations.len())),
        )
        .when(rs.selected_conversation_id.is_some(), |el| {
            el.child(ctx_btn(
                "rt-del-conv",
                "Delete",
                false,
                theme,
                cx.listener(|this, _, _, cx| this.delete_selected_conversation_async(cx)),
            ))
        });

    div()
        .flex()
        .flex_col()
        .w(px(280.0))
        .min_h_0()
        .gap(px(SPACE_SM))
        .pr(px(SPACE_SM))
        .border_r_1()
        .border_color(theme.border_subtle)
        .child(header)
        .child(list)
}
