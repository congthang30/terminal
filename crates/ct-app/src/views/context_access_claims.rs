use std::path::Path;

use ct_core::context::generate_provider_templates;
use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens,
};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_claims_and_providers_section(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut claims_box = div().flex().flex_col().gap(px(SPACE_XS));
    if view.claims.is_empty() {
        claims_box = claims_box.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No active advisory file claims in selected thread."),
        );
    } else {
        for claim in &view.claims {
            let cid = claim.id.clone();
            claims_box = claims_box.child(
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
                                "{} · owner={} · epoch {} (advisory only)",
                                claim.display_path, claim.owner_principal, claim.fencing_epoch
                            )),
                    )
                    .child(ctx_btn(
                        format!("ctx-rel-claim-{}", claim.id),
                        "Release",
                        false,
                        theme,
                        cx.listener(move |this, _, _, cx| {
                            this.release_claim_async(cid.clone(), cx)
                        }),
                    )),
            );
        }
    }

    let templates = generate_provider_templates(Path::new("/usr/bin/ct-context-mcp"));
    let mut prov_box = div().flex().flex_col().gap(px(SPACE_XS));
    for tpl in templates {
        let cmd = tpl.register_command.clone();
        prov_box = prov_box.child(
            div()
                .id(SharedString::from(format!("ctx-prov-{}", tpl.provider_id)))
                .flex()
                .items_center()
                .justify_between()
                .gap(px(SPACE_SM))
                .p(px(SPACE_SM))
                .rounded(px(RADIUS_CONTROL))
                .border_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_overlay)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(FONT_SIZE_SMALL))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(format!("{} — L3: {}", tpl.display_name, tpl.level3_status)),
                        )
                        .child(
                            div()
                                .text_size(px(FONT_SIZE_SMALL))
                                .text_color(theme.text_dim)
                                .child(tpl.register_command),
                        ),
                )
                .child(ctx_btn(
                    format!("ctx-copy-prov-{}", tpl.provider_id),
                    "Copy Setup",
                    false,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.copy_provider_setup_cmd(cmd.clone(), cx)
                    }),
                )),
        );
    }

    div()
        .flex()
        .flex_col()
        .gap(px(SPACE_MD))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Advisory File Claims (Conflict Warning — Not an OS Lock)"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(div().flex_1().child(view.claim_path_input.clone()))
                .child(ctx_btn(
                    "ctx-claim-add",
                    "+ Claim File",
                    true,
                    theme,
                    cx.listener(|this, _, _, cx| this.acquire_claim_from_input(cx)),
                )),
        )
        .child(claims_box)
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Provider MCP Setup & Auto-Publish Capability Matrix"),
        )
        .child(prov_box)
}
