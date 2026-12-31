use ct_core::shared_runtime::TokenBudgetPreset;
use gpui::{Context, FontWeight, MouseButton, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_MD, SPACE_SM, ThemeTokens,
};
use crate::views::context_render::ctx_btn;
use crate::views::context_runtime_detail::render_inspector_col;
use crate::views::context_runtime_state::{format_health_summary, format_storage_kb};
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_runtime_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let rs = &view.runtime_state;
    let mcp_on = view.shared_runtime.is_mcp_enabled();
    let health_line = rs.health.as_ref().map_or_else(
        || "Click 'Refresh Runtime' to load SQLite health, conversations, and agents.".to_string(),
        |h| {
            format!(
                "{} · {}",
                format_health_summary(h),
                format_storage_kb(h.storage_bytes)
            )
        },
    );

    let controls = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .pb(px(SPACE_SM))
        .border_b_1()
        .border_color(theme.border_subtle)
        .child(ctx_btn(
            "rt-refresh",
            if rs.is_loading {
                "Loading..."
            } else {
                "Refresh Runtime"
            },
            true,
            theme,
            cx.listener(|this, _, _, cx| this.refresh_runtime_panel_async(cx)),
        ))
        .child(ctx_btn(
            "rt-toggle-mcp",
            if mcp_on { "MCP: ON" } else { "MCP: OFF" },
            mcp_on,
            theme,
            cx.listener(|this, _, _, cx| this.toggle_mcp_adapter_mode(cx)),
        ))
        .child(ctx_btn(
            "rt-gen-proj",
            "Generate .ct-context/",
            false,
            theme,
            cx.listener(|this, _, _, cx| this.generate_projections_async(cx)),
        ))
        .child(ctx_btn(
            "rt-inspect",
            "Inspect Context",
            false,
            theme,
            cx.listener(|this, _, _, cx| this.inspect_compiled_context_async(cx)),
        ))
        .child(render_budget_selector(rs.budget_preset, theme, cx));

    let health_bar = div()
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(theme.text_muted)
        .child(health_line);

    let columns = div()
        .flex()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .gap(px(SPACE_MD))
        .child(render_conversations_col(view, theme, cx))
        .child(render_inspector_col(view, theme));

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .p(px(SPACE_MD))
        .gap(px(SPACE_SM))
        .overflow_hidden()
        .child(controls)
        .child(health_bar)
        .child(columns)
}

fn render_budget_selector(
    active: TokenBudgetPreset,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let presets = [
        ("1K", TokenBudgetPreset::Minimal),
        ("3K", TokenBudgetPreset::Standard),
        ("8K", TokenBudgetPreset::Extended),
        ("16K", TokenBudgetPreset::Deep),
    ];
    let mut row = div().flex().items_center().gap(px(4.0)).child(
        div()
            .text_size(px(FONT_SIZE_SMALL))
            .text_color(theme.text_dim)
            .child("Budget:"),
    );
    for (label, preset) in presets {
        row = row.child(ctx_btn(
            format!("rt-budget-{label}"),
            label,
            active == preset,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.runtime_state.budget_preset = preset;
                cx.notify();
            }),
        ));
    }
    row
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
                .child("No captured conversations yet."),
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
