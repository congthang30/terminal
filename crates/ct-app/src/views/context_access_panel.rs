use crate::theme::ui_px as px;
use ct_core::context::AuthorizationMode;
use gpui::{Context, FontWeight, SharedString, div, prelude::*};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
    ThemeTokens,
};
use crate::views::context_access_claims::render_claims_and_providers_section;
use crate::views::context_access_pairs::render_pending_pairs_section;
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_access_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mcp_enabled = view.runtime_state.mcp_enabled;
    let pair_open = view.pairing_window_open;
    let ipc_live = view.shared_runtime.is_ipc_running();
    let sock_display = view
        .shared_runtime
        .socket_path()
        .to_string_lossy()
        .into_owned();
    let selected_doc = view
        .selected_entry
        .as_ref()
        .map(|e| e.meta.entry_ref.clone());
    let pending_box = render_pending_pairs_section(view, selected_doc, theme, cx);

    let mut panes_box = div().flex().flex_col().gap(px(SPACE_XS));
    for pane in &view.active_panes {
        let pid_ro = pane.pane_id.clone();
        let pid_rw = pane.pane_id.clone();
        let shell_pid = pane.pid;
        let label = if pane.title.is_empty() {
            pane.agent_label.clone()
        } else {
            pane.title.clone()
        };
        let label_ro = label.clone();
        let label_rw = label.clone();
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
                        .child(format!(
                            "{label} (PID {shell_pid} · {})",
                            pane.status.label()
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(SPACE_XS))
                        .child(ctx_btn(
                            format!("ctx-grant-ro-{}", pane.pane_id),
                            "Grant Read-Only",
                            false,
                            theme,
                            cx.listener(move |this, _, _, cx| {
                                this.authorize_managed_pane_async(
                                    pid_ro.clone(),
                                    shell_pid,
                                    label_ro.clone(),
                                    AuthorizationMode::ReadOnly,
                                    cx,
                                )
                            }),
                        ))
                        .child(ctx_btn(
                            format!("ctx-grant-rw-{}", pane.pane_id),
                            "Grant Read+Write",
                            true,
                            theme,
                            cx.listener(move |this, _, _, cx| {
                                this.authorize_managed_pane_async(
                                    pid_rw.clone(),
                                    shell_pid,
                                    label_rw.clone(),
                                    AuthorizationMode::ExplicitUserThreadWrite,
                                    cx,
                                )
                            }),
                        )),
                ),
        );
    }

    let mut grants_box = div().flex().flex_col().gap(px(SPACE_XS));
    if view.grants.is_empty() {
        grants_box = grants_box.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No active permissions."),
        );
    } else {
        for g in &view.grants {
            let gid = g.id.clone();
            let live = view
                .live_connections
                .iter()
                .find(|c| c.grant_id.as_ref() == Some(&g.id));
            let live_badge =
                live.map_or("SQLite Grant (awaiting MCP connect)", |c| c.status.label());
            let scope_tag = if g.scope.single_doc_ref.is_some() {
                "1-Doc"
            } else if g.scope.allowed_write_kinds.is_empty() {
                "Read-Only"
            } else if g.conversation_key.is_some() {
                "Conv Read+Write"
            } else {
                "Explicit Read+Write"
            };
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
                                "{} · {} · {} · {} · thread {}",
                                g.principal,
                                scope_tag,
                                g.scope.verification_level.label(),
                                live_badge,
                                g.thread_id.as_str()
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
        .id("ctx-access-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(SPACE_MD))
        .p(px(SPACE_LG))
        .when(mcp_enabled, |el| {
            el.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_STATUS))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.text_primary)
                            .child(format!(
                                "MCP Bootstrap & Manual Pairing (IPC: {})",
                                if ipc_live { "Running" } else { "Stopped" }
                            )),
                    )
                    .child(ctx_btn(
                        "ctx-pair-window",
                        if pair_open {
                            "Close Pairing Window"
                        } else {
                            "Open Pairing Window (120s)"
                        },
                        pair_open,
                        theme,
                        cx.listener(|this, _, _, cx| this.toggle_pairing_window(cx)),
                    )),
            )
            .child(
                div()
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(theme.text_dim)
                    .child(format!("Bootstrap socket: {sock_display}")),
            )
            .child(pending_box)
            .child(
                div()
                    .text_size(px(FONT_SIZE_SMALL))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child("Give a pane access to the selected thread"),
            )
            .child(panes_box)
        })
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Active permissions"),
        )
        .child(grants_box)
        .child(render_claims_and_providers_section(view, theme, cx))
}
