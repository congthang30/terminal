use ct_core::shared_runtime::TokenBudgetPreset;
use gpui::{Context, FontWeight, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens,
};
use crate::views::context_render::{ctx_btn, render_notice_bar};
use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

pub(crate) fn render_agent_selector_row(
    view: &ContextPanelView,
    id_prefix: &'static str,
    label: &'static str,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let rs = &view.runtime_state;
    let mut row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_SM))
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(label),
        );
    if rs.agents.is_empty() {
        row = row.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child("No registered agent instances yet."),
        );
    } else {
        for agent in &rs.agents {
            let is_sel = rs.selected_inspect_agent_id.as_ref() == Some(&agent.instance_id);
            let iid = agent.instance_id.clone();
            row = row.child(ctx_btn(
                format!("{id_prefix}-{}", agent.instance_id.as_str()),
                format!("{} ({})", agent.display_name, agent.provider_id.as_str()),
                is_sel,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.select_runtime_agent(iid.clone(), cx);
                }),
            ));
        }
    }
    row
}

pub(crate) fn render_budget_selector(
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
            .child("Delivery Budget:"),
    );
    for (label, preset) in presets {
        row = row.child(ctx_btn(
            format!("rt-budget-{label}"),
            label,
            active == preset,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.set_delivery_budget(preset, cx);
            }),
        ));
    }
    row
}

pub(crate) fn render_disabled_state(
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

pub(crate) fn render_inspector_col(
    view: &ContextPanelView,
    theme: &ThemeTokens,
) -> impl IntoElement + use<> {
    let rs = &view.runtime_state;
    let mut scroll = div()
        .id("rt-detail-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .gap(px(SPACE_SM))
        .overflow_y_scroll();

    if !rs.conflicts.is_empty() {
        scroll = scroll.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.status_error)
                .child(format!("Conflicts detected: {}", rs.conflicts.len())),
        );
    }

    if !rs.selected_messages.is_empty() {
        scroll = scroll.child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(format!("Exact Messages ({})", rs.selected_messages.len())),
        );
        for m in &rs.selected_messages {
            scroll = scroll.child(
                div()
                    .p(px(SPACE_SM))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_overlay)
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_dim)
                            .child(format!(
                                "#{} {:?} · rev {} · {:?}",
                                m.sequence, m.role, m.revision, m.completion
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_primary)
                            .child(m.body.clone()),
                    ),
            );
        }
    }

    if let Some(ref pkg) = rs.compiled_preview {
        scroll = scroll.child(
            div()
                .p(px(SPACE_SM))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(theme.border_focused)
                .bg(theme.bg_overlay)
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(format!(
                            "Context Inspector · {}/{} tokens · rev {} · truncated={}",
                            pkg.estimated_tokens,
                            pkg.budget_tokens,
                            pkg.workspace_revision,
                            pkg.truncated
                        )),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_muted)
                        .child(pkg.rendered_text.clone()),
                ),
        );
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .child(scroll)
}
