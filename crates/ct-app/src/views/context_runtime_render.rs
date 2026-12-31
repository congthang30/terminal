use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens,
};
use crate::views::context_render::ctx_btn;
use crate::views::context_runtime_detail::{render_budget_selector, render_inspector_col};
use crate::views::context_runtime_state::{format_health_summary, format_storage_kb};
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_conversations_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p(px(SPACE_MD))
        .gap(px(SPACE_MD))
        .overflow_hidden()
        .child(render_conversations_col(view, theme, cx))
        .child(render_inspector_col(view, theme))
}

pub(crate) fn render_inspector_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let rs = &view.runtime_state;
    let mut agent_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("Inspect as agent:"),
        );
    if rs.agents.is_empty() {
        agent_row = agent_row.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child("No registered agent instances yet."),
        );
    } else {
        for agent in &rs.agents {
            let is_sel = rs.selected_inspect_agent_id.as_ref() == Some(&agent.instance_id);
            let iid = agent.instance_id.clone();
            agent_row = agent_row.child(ctx_btn(
                format!("rt-agent-{}", agent.instance_id.as_str()),
                format!("{} ({})", agent.display_name, agent.provider_id.as_str()),
                is_sel,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.runtime_state.selected_inspect_agent_id = Some(iid.clone());
                    this.runtime_state.compiled_preview = None;
                    this.runtime_state.selected_messages.clear();
                    this.refresh_runtime_panel_async(cx);
                    cx.notify();
                }),
            ));
        }
    }

    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .child(div().w(px(280.0)).child(view.search_input.clone()))
        .child(render_budget_selector(rs.budget_preset, theme, cx))
        .child(ctx_btn(
            "rt-inspect",
            "Inspect Context",
            true,
            theme,
            cx.listener(|this, _, _, cx| this.inspect_compiled_context_async(cx)),
        ));

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p(px(SPACE_MD))
        .gap(px(SPACE_SM))
        .overflow_hidden()
        .child(agent_row)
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
        || "Click 'Refresh' to load SQLite health, sessions, and storage metrics.".to_string(),
        |h| {
            format!(
                "{} · {}",
                format_health_summary(h),
                format_storage_kb(h.storage_bytes)
            )
        },
    );
    let sync_line = match (&rs.last_sync_error, rs.last_sync_ms) {
        (Some(err), _) => format!("Last sync error: {err}"),
        (None, Some(ms)) => format!(
            "Last successful sync: ts={ms} ({} new messages)",
            rs.last_synced_count
        ),
        (None, None) => "Waiting for first native session sync tick...".to_string(),
    };

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p(px(SPACE_LG))
        .gap(px(SPACE_MD))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Native Session Sync & Storage Health"),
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
                .child(render_budget_selector(rs.budget_preset, theme, cx))
                .child(ctx_btn(
                    "rt-rebuild-conv-fts",
                    "Rebuild Conversation Index",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.rebuild_conversation_index_async(cx)),
                )),
        )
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

    if rs.conversations.is_empty() {
        list = list.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No captured conversations yet. Open Agy, Codex, or Claude to sync."),
        );
    } else {
        for c in &rs.conversations {
            let is_sel = rs.selected_conversation_id.as_ref() == Some(&c.conversation_id);
            let cid = c.conversation_id.clone();
            let owner = c.owner_instance_id.clone();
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
                            this.load_conversation_messages_async(cid.clone(), owner.clone(), cx);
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
                            .child(format!("{} msgs · {:?}", c.message_count, c.sharing_scope)),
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
