use std::path::PathBuf;

use crate::theme::ui_px as px;
use ct_core::context::generate_provider_templates;
use gpui::{Context, FontWeight, SharedString, div, prelude::*};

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

    let any_kill_active = view
        .auto_publish_policies
        .iter()
        .any(|p| p.kill_switch_active);
    let mcp_bin = resolve_mcp_binary_path();
    let templates = generate_provider_templates(&mcp_bin);
    let mut prov_box = div().flex().flex_col().gap(px(SPACE_XS));
    for tpl in templates {
        let cmd = tpl.register_command.clone();
        let pid = tpl.provider_id.clone();
        let is_agy = pid == "agy";
        let policy = view
            .auto_publish_policies
            .iter()
            .find(|p| p.provider_id == pid);
        let l3_summary = if is_agy {
            "UNSUPPORTED (NO-GO: Stop hook lacks verified final text — use Level 1/2)".to_string()
        } else if let Some(pol) = policy {
            let state = if pol.kill_switch_active {
                "KILL SWITCH ACTIVE"
            } else if pol.enabled {
                "Enabled (Conversation-Verified)"
            } else {
                "Disabled"
            };
            let vers = if pol.allowed_versions.is_empty() {
                "none".to_string()
            } else {
                pol.allowed_versions.join(",")
            };
            let last_pub = pol.last_publish_ref.as_deref().unwrap_or("none");
            let last_rej = pol.last_reject_reason.as_deref().unwrap_or("none");
            format!("{state} · versions=[{vers}] · last_pub={last_pub} · last_rej={last_rej}")
        } else {
            format!(
                "{} (requires verified conversation binding)",
                tpl.level3_status
            )
        };

        let mut action_row = div().flex().items_center().gap(px(SPACE_XS)).child(ctx_btn(
            format!("ctx-copy-prov-{}", tpl.provider_id),
            "Copy Setup",
            false,
            theme,
            cx.listener(move |this, _, _, cx| this.copy_provider_setup_cmd(cmd.clone(), cx)),
        ));
        if !is_agy {
            let is_killed = policy.is_some_and(|p| p.kill_switch_active);
            let pid_ks = pid.clone();
            let pid_rev = pid;
            action_row = action_row
                .child(ctx_btn(
                    format!("ctx-ap-ks-{}", tpl.provider_id),
                    if is_killed {
                        "Clear Kill"
                    } else {
                        "Kill Switch"
                    },
                    is_killed,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.set_auto_publish_kill_switch_async(
                            Some(pid_ks.clone()),
                            !is_killed,
                            cx,
                        )
                    }),
                ))
                .child(ctx_btn(
                    format!("ctx-ap-rev-{}", tpl.provider_id),
                    "Disable & Revoke",
                    false,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.revoke_auto_publish_policy_async(pid_rev.clone(), cx)
                    }),
                ));
        }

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
                                .child(format!("{} — L3: {l3_summary}", tpl.display_name)),
                        )
                        .child(
                            div()
                                .text_size(px(FONT_SIZE_SMALL))
                                .text_color(theme.text_dim)
                                .child(tpl.register_command),
                        ),
                )
                .child(action_row),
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
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_size(px(FONT_SIZE_STATUS))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Provider MCP Setup & Auto-Publish Consent Controls"),
                )
                .child(ctx_btn(
                    "ctx-ap-kill-all",
                    if any_kill_active {
                        "Clear Workspace Kill Switch"
                    } else {
                        "Workspace Kill Switch"
                    },
                    any_kill_active,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.set_auto_publish_kill_switch_async(None, !any_kill_active, cx)
                    }),
                )),
        )
        .child(prov_box)
}

fn resolve_mcp_binary_path() -> PathBuf {
    let bin_name = if cfg!(windows) {
        "ct-context-mcp.exe"
    } else {
        "ct-context-mcp"
    };
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(bin_name);
        if sibling.is_file() {
            return sibling;
        }
    }
    let sys = PathBuf::from("/usr/bin").join(bin_name);
    if sys.is_file() {
        sys
    } else {
        PathBuf::from(bin_name)
    }
}
