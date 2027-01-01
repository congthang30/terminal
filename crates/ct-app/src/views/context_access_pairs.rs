use crate::theme::ui_px as px;
use ct_core::context::{AuthorizationMode, EntryRef, ProviderId};
use gpui::{Context, FontWeight, div, prelude::*};

use crate::theme::{FONT_SIZE_SMALL, RADIUS_CONTROL, SPACE_SM, SPACE_XS, ThemeTokens};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

const PROVIDER_CHOICES: &[(&str, Option<&str>)] = &[
    ("Unknown", None),
    ("Codex", Some("codex")),
    ("Agy", Some("agy")),
    ("Claude", Some("claude")),
    ("Gemini", Some("gemini")),
];

pub(crate) fn render_pending_pairs_section(
    view: &ContextPanelView,
    selected_doc: Option<EntryRef>,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut pending_box = div().flex().flex_col().gap(px(SPACE_XS));
    if view.pending_pairs.is_empty() {
        pending_box = pending_box.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(if view.pairing_window_open {
                    "Pairing window open. Ask your CLI to call context_pair_info to appear here."
                } else {
                    "No pending MCP pairing requests. Open Pairing Window to bind a manual CLI."
                }),
        );
        return pending_box;
    }

    let mut prov_row = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_XS))
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child("Confirm Provider Label:"),
        );
    for &(label, prov_id) in PROVIDER_CHOICES {
        let active = view.pair_provider_override.as_deref() == prov_id;
        let next_val = prov_id.map(str::to_string);
        prov_row = prov_row.child(ctx_btn(
            format!("ctx-pair-prov-{}", prov_id.unwrap_or("unknown")),
            label,
            active,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.pair_provider_override = next_val.clone();
                cx.notify();
            }),
        ));
    }
    pending_box = pending_box.child(prov_row);

    for pair in &view.pending_pairs {
        let pid_ro = pair.pair_id.clone();
        let pid_rw = pair.pair_id.clone();
        let pid_doc = pair.pair_id.clone();
        let pid_rej = pair.pair_id.clone();
        let confirmed_prov = view
            .pair_provider_override
            .as_deref()
            .and_then(|raw| ProviderId::parse(raw).ok());
        let prov_display = confirmed_prov
            .as_ref()
            .map(|p| format!("{} (user-confirmed)", p.as_str()))
            .or_else(|| {
                pair.provider_hint
                    .as_ref()
                    .map(|h| format!("{h} (unverified hint)"))
            })
            .unwrap_or_else(|| "Unknown provider".to_string());
        let label = confirmed_prov
            .as_ref()
            .map(|p| p.as_str().to_string())
            .or_else(|| pair.provider_hint.clone())
            .unwrap_or_else(|| format!("Unknown MCP PID {}", pair.peer_pid));
        let label_rw = label.clone();
        let label_doc = label.clone();
        let prov_ro = confirmed_prov.clone();
        let prov_rw = confirmed_prov.clone();
        let prov_doc = confirmed_prov;
        let doc_ref = selected_doc.clone();

        let mut btns = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(SPACE_XS))
            .child(ctx_btn(
                format!("ctx-pair-ro-{}", pair.pair_id),
                "Approve Read-Only",
                true,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.approve_pending_pair_async(
                        pid_ro.clone(),
                        AuthorizationMode::ReadOnly,
                        prov_ro.clone(),
                        label.clone(),
                        cx,
                    )
                }),
            ))
            .child(ctx_btn(
                format!("ctx-pair-rw-{}", pair.pair_id),
                "Approve Read+Write",
                false,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.approve_pending_pair_async(
                        pid_rw.clone(),
                        AuthorizationMode::ExplicitUserThreadWrite,
                        prov_rw.clone(),
                        label_rw.clone(),
                        cx,
                    )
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
                        AuthorizationMode::SingleDocument(eref.clone()),
                        prov_doc.clone(),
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
                .gap(px(SPACE_SM))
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
                                .child(format!(
                                    "Fingerprint: {} · {prov_display}",
                                    pair.fingerprint
                                )),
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
    pending_box
}
