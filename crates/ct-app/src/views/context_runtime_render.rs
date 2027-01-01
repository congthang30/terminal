use crate::theme::ui_px as px;
use gpui::{Context, FontWeight, MouseButton, div, prelude::*};

use crate::theme::{FONT_SIZE_SMALL, FONT_SIZE_STATUS, SPACE_MD, SPACE_SM, ThemeTokens};
use crate::views::context_reader::render_agent_selector_row;
use crate::views::context_render::ctx_btn;
use crate::views::context_runtime_detail::{
    render_budget_selector, render_delete_conv_confirm, render_inspector_col, scope_label,
};
pub(crate) use crate::views::context_sync_render::render_sync_health_panel;
use crate::views::context_view::ContextPanelView;
use crate::views::primitives::{ButtonTone, ui_button};

pub(crate) fn render_conversations_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let confirm_bar = render_delete_conv_confirm(view, theme, cx);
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
        .when_some(confirm_bar, |el, bar| el.child(bar))
        .when(
            view.runtime_state.selected_inspect_agent_id.is_some(),
            |el| {
                el.child(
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
            },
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
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("Preview only (does not send to any agent). Empty query uses default workspace summary prompt."),
        )
        .child(render_inspector_col(view, theme))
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
        .overflow_y_scroll();

    if rs.conversations.is_empty() {
        list = list.child(
            div()
                .py(px(SPACE_SM))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(if rs.is_loading {
                    "Loading authorized conversations…"
                } else {
                    "This agent has no authorized conversations to show yet."
                }),
        );
    } else {
        for c in &rs.conversations {
            let is_sel = rs.selected_conversation_id.as_ref() == Some(&c.conversation_id);
            let cid = c.conversation_id.clone();
            list = list.child(
                div()
                    .id(format!("rt-conv-{}", c.conversation_id.as_str()))
                    .px(px(SPACE_SM))
                    .py(px(6.0))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .bg(if is_sel {
                        theme.bg_active_surface
                    } else {
                        gpui::transparent_black()
                    })
                    .cursor_pointer()
                    .hover(|s| s.bg(theme.bg_hover))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.runtime_state.pending_delete_conv_id = None;
                            this.load_conversation_messages_async(cid.clone(), cx);
                        }),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .font_weight(if is_sel {
                                FontWeight::SEMIBOLD
                            } else {
                                FontWeight::NORMAL
                            })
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
                            .text_color(theme.text_dim)
                            .child(format!(
                                "{} msgs · {}",
                                c.message_count,
                                scope_label(c.sharing_scope)
                            )),
                    ),
            );
        }
        if rs.conversations.len() >= 50 {
            list = list.child(
                div()
                    .p(px(SPACE_SM))
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(theme.text_dim)
                    .child("Showing first 50 authorized conversations."),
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
            el.child(ui_button(
                "rt-del-conv",
                "Delete…",
                ButtonTone::Danger,
                true,
                theme,
                cx.listener(|this, _, _, cx| {
                    this.runtime_state.pending_delete_conv_id =
                        this.runtime_state.selected_conversation_id.clone();
                    cx.notify();
                }),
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
