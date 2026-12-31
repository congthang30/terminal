use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
    ThemeTokens,
};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_access_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut panes_box = div().flex().flex_col().gap(px(SPACE_XS));
    for pane in &view.active_panes {
        let pid = pane.pane_id.clone();
        let label = if pane.title.is_empty() {
            pane.agent_label.clone()
        } else {
            pane.title.clone()
        };
        let label_for_cb = label.clone();
        panes_box = panes_box.child(
            div()
                .id(SharedString::from(format!("ctx-assign-{}", pane.pane_id)))
                .flex()
                .items_center()
                .justify_between()
                .p(px(SPACE_SM))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_overlay)
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_primary)
                        .child(format!("{label} ({})", pane.status.label())),
                )
                .child(ctx_btn(
                    format!("ctx-grant-btn-{}", pane.pane_id),
                    "Allow Selected Thread",
                    true,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.grant_agent_pane_to_selected_thread(
                            pid.clone(),
                            label_for_cb.clone(),
                            cx,
                        )
                    }),
                )),
        );
    }

    let mut grants_box = div().flex().flex_col().gap(px(SPACE_XS));
    if view.grants.is_empty() {
        grants_box = grants_box.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No active scoped grants."),
        );
    } else {
        for g in &view.grants {
            let gid = g.id.clone();
            grants_box = grants_box.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .p(px(SPACE_SM))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_overlay)
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_primary)
                            .child(format!(
                                "{} · thread {} · epoch {}",
                                g.principal,
                                g.thread_id.as_str(),
                                g.binding_epoch
                            )),
                    )
                    .child(ctx_btn(
                        format!("ctx-revoke-{}", g.id.as_str()),
                        "Revoke",
                        false,
                        theme,
                        cx.listener(move |this, _, _, cx| this.revoke_grant_by_id(gid.clone(), cx)),
                    )),
            );
        }
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(SPACE_MD))
        .p(px(SPACE_LG))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Assign Agents & Manage Scoped Grants"),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("Revoking a grant blocks future tool calls, but cannot erase text already in a provider's conversation memory."),
        )
        .child(panes_box)
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Active Grants"),
        )
        .child(grants_box)
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Provider Auto-Publish Capability Matrix (Level 3 disabled by default)"),
        )
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("Codex: L1/L2 Ready, L3 Guarded (opt-in) · Claude: L1/L2 Ready, L3 Guarded · Gemini: L1/L2 Ready, L3 Guarded · Agy: L1/L2 Ready, L3 UNSUPPORTED (fail-closed)"),
        )
}
