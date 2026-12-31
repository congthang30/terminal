use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
    ThemeTokens,
};
use crate::views::context_access_claims::render_claims_and_providers_section;
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_access_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let pair_open = view.context_host.is_pairing_window_open();
    let ipc_live = view.context_host.is_ipc_running();
    let sock_display = view
        .context_host
        .socket_path()
        .to_string_lossy()
        .into_owned();
    let selected_doc = view
        .selected_entry
        .as_ref()
        .map(|e| e.meta.entry_ref.clone());

    let mut pending_box = div().flex().flex_col().gap(px(SPACE_XS));
    if view.pending_pairs.is_empty() {
        pending_box = pending_box.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(if pair_open {
                    "Pairing window open. Ask your CLI to call context_pair_info to appear here."
                } else {
                    "No pending MCP pairing requests. Open Pairing Window to bind a manual CLI."
                }),
        );
    } else {
        for pair in &view.pending_pairs {
            let pid_thread = pair.pair_id.clone();
            let pid_doc = pair.pair_id.clone();
            let pid_rej = pair.pair_id.clone();
            let label = pair
                .provider_hint
                .clone()
                .unwrap_or_else(|| format!("MCP PID {}", pair.peer_pid));
            let label_doc = label.clone();
            let doc_ref = selected_doc.clone();
            let mut btns = div().flex().items_center().gap(px(SPACE_XS)).child(ctx_btn(
                format!("ctx-pair-ok-{}", pair.pair_id),
                "Approve Thread",
                true,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.approve_pending_pair_async(pid_thread.clone(), None, label.clone(), cx)
                }),
            ));
            if let Some(eref) = doc_ref {
                btns = btns.child(ctx_btn(
                    format!("ctx-pair-1doc-{}", pair.pair_id),
                    "Approve 1-Doc",
                    false,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.approve_pending_pair_async(
                            pid_doc.clone(),
                            Some(eref.clone()),
                            label_doc.clone(),
                            cx,
                        )
                    }),
                ));
            }
            btns = btns.child(ctx_btn(
                format!("ctx-pair-rej-{}", pair.pair_id),
                "Reject",
                false,
                theme,
                cx.listener(move |this, _, _, cx| this.reject_pending_pair(pid_rej.clone(), cx)),
            ));
            pending_box = pending_box.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .p(px(SPACE_SM))
                    .rounded(px(RADIUS_CONTROL))
                    .border_1()
                    .border_color(theme.border_focused)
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
                                    .child(format!("Fingerprint: {}", pair.fingerprint)),
                            )
                            .child(
                                div()
                                    .text_size(px(FONT_SIZE_SMALL))
                                    .text_color(theme.text_dim)
                                    .child(format!(
                                        "PID {} · {} · conn {}",
                                        pair.peer_pid,
                                        pair.verification_level.label(),
                                        pair.connection_id.as_str()
                                    )),
                            ),
                    )
                    .child(btns),
            );
        }
    }

    let mut panes_box = div().flex().flex_col().gap(px(SPACE_XS));
    for pane in &view.active_panes {
        let pid = pane.pane_id.clone();
        let shell_pid = pane.pid;
        let label = if pane.title.is_empty() {
            pane.agent_label.clone()
        } else {
            pane.title.clone()
        };
        let label_cb = label.clone();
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
                .child(ctx_btn(
                    format!("ctx-grant-btn-{}", pane.pane_id),
                    "Authorize Pane for Thread",
                    true,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        this.authorize_managed_pane_async(
                            pid.clone(),
                            shell_pid,
                            label_cb.clone(),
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
                .child("No active scoped grants in SQLite."),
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
                                "{} · {} · thread {} · epoch {}",
                                g.principal,
                                live_badge,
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
        .id("ctx-access-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .gap(px(SPACE_MD))
        .p(px(SPACE_LG))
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
                .child("Managed Terminal Panes (PID Ancestry Verified)"),
        )
        .child(panes_box)
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Active Scoped Grants & Live Connections"),
        )
        .child(grants_box)
        .child(render_claims_and_providers_section(view, theme, cx))
}
