use crate::theme::ui_px as px;
use ct_core::shared_runtime::{
    ConversationRole, ConversationSharingScope, MessageCompletionState, TokenBudgetPreset,
};
use gpui::{Context, FontWeight, div, prelude::*};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, ThemeTokens,
};
use crate::views::context_render::{ctx_btn, render_notice_bar};
use crate::views::context_view::{ContextPanelView, ContextSubPanel, ContextTogglePhase};
use crate::views::primitives::{ButtonTone, NoticeTone, ui_button, ui_notice};

pub(crate) fn render_delete_conv_confirm(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> Option<gpui::AnyElement> {
    let pending_id = view.runtime_state.pending_delete_conv_id.as_ref()?;
    let label = view
        .runtime_state
        .conversations
        .iter()
        .find(|c| &c.conversation_id == pending_id)
        .map(|c| format!("{} ({})", c.owner_display_name, c.provider_id.as_str()))
        .unwrap_or_else(|| pending_id.as_str().to_string());
    let detail = format!(
        "Deleting '{label}' replaces message bodies with [deleted] and purges FTS search. Cancel makes no change."
    );
    Some(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(SPACE_MD))
            .child(div().flex_1().child(ui_notice(
                NoticeTone::Error,
                "Confirm permanent conversation delete",
                detail,
                theme,
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(ui_button(
                        "rt-del-cancel",
                        "Cancel",
                        ButtonTone::Secondary,
                        true,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.runtime_state.pending_delete_conv_id = None;
                            cx.notify();
                        }),
                    ))
                    .child(ui_button(
                        "rt-del-confirm",
                        "Delete & purge FTS",
                        ButtonTone::Danger,
                        true,
                        theme,
                        cx.listener(|this, _, _, cx| {
                            this.runtime_state.pending_delete_conv_id = None;
                            this.delete_selected_conversation_async(cx);
                        }),
                    )),
            )
            .into_any_element(),
    )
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
            .child("Context size (tokens)"),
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
        _ => "Enable Shared Context",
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
        .child("Enable sharing to sync local conversations and let agents see messages they have permission to read.");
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

    if view.sub_panel == ContextSubPanel::Conversations && !rs.selected_messages.is_empty() {
        scroll = scroll.child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child(format!("Messages ({})", rs.selected_messages.len())),
        );
        for m in &rs.selected_messages {
            scroll = scroll.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .py(px(SPACE_SM))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_dim)
                            .child(message_label(m.role, m.completion)),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_primary)
                            .child(m.body.clone()),
                    ),
            );
        }
        if rs.selected_messages.len() >= 50 {
            scroll = scroll.child(
                div()
                    .py(px(SPACE_SM))
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(theme.text_dim)
                    .child("Showing first 50 messages (page limit)."),
            );
        }
    }

    if view.sub_panel == ContextSubPanel::Inspector
        && let Some(ref pkg) = rs.compiled_preview
    {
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
                            "Preview · {} of {} tokens{}",
                            pkg.estimated_tokens,
                            pkg.budget_tokens,
                            if pkg.truncated { " · shortened" } else { "" }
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

pub(crate) fn scope_label(scope: ConversationSharingScope) -> &'static str {
    match scope {
        ConversationSharingScope::Private => "Private",
        ConversationSharingScope::TaskShared => "Task",
        ConversationSharingScope::ThreadShared => "Thread",
        ConversationSharingScope::WorkspaceShared => "Workspace",
        ConversationSharingScope::FullConversationShared => "Full conversation",
    }
}

fn message_label(role: ConversationRole, state: MessageCompletionState) -> String {
    let speaker = match role {
        ConversationRole::User => "User",
        ConversationRole::Assistant => "Assistant",
        ConversationRole::ToolSummary => "Tool summary",
    };
    match state {
        MessageCompletionState::Final => speaker.into(),
        MessageCompletionState::Partial => format!("{speaker} · partial"),
        MessageCompletionState::Interrupted => format!("{speaker} · interrupted"),
        MessageCompletionState::Edited => format!("{speaker} · edited"),
        MessageCompletionState::Superseded => format!("{speaker} · replaced"),
    }
}
