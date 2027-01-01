use crate::theme::ui_px as px;
use ct_core::opener::open_external_url;
use ct_core::views::ports::PortEntry;
use gpui::{Context, FontWeight, div, prelude::*};

use crate::theme::{FONT_SIZE_SMALL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens};
use crate::views::ports_view::{PortsView, ProtoFilter};
use crate::views::primitives::{ButtonTone, NoticeTone, ui_button, ui_empty_state, ui_notice};

pub(crate) fn render_kill_confirm(
    pid: u32,
    port: u16,
    proc_name: &str,
    theme: &ThemeTokens,
    cx: &mut Context<PortsView>,
) -> impl IntoElement {
    let detail = format!(
        "Process '{proc_name}' (PID {pid}) on port {port} will receive SIGTERM. Cancel makes no change."
    );
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(SPACE_MD))
        .px(px(SPACE_MD))
        .py(px(SPACE_SM))
        .border_b_1()
        .border_color(theme.border_danger)
        .bg(theme.bg_danger_surface)
        .child(div().flex_1().child(ui_notice(
            NoticeTone::Error,
            format!("Confirm SIGTERM · PID {pid} (port {port})"),
            detail,
            theme,
        )))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(ui_button(
                    "pt-kill-cancel",
                    "Cancel",
                    ButtonTone::Secondary,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.cancel_kill(cx)),
                ))
                .child(ui_button(
                    "pt-kill-confirm",
                    format!("Send SIGTERM ({pid})"),
                    ButtonTone::Danger,
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.confirm_kill_pid(cx)),
                )),
        )
}

pub(crate) fn render_ports_table(
    filtered: Vec<PortEntry>,
    theme: &ThemeTokens,
    cx: &mut Context<PortsView>,
) -> impl IntoElement {
    let mut table = div()
        .id("ports-table-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(
            div()
                .flex()
                .px(px(SPACE_MD))
                .py(px(SPACE_SM))
                .border_b_1()
                .border_color(theme.border_subtle)
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_dim)
                .child(div().w(px(80.0)).child("PORT"))
                .child(div().w(px(80.0)).child("PROTO"))
                .child(div().w(px(150.0)).child("ADDRESS"))
                .child(div().w(px(90.0)).child("PID"))
                .child(div().w(px(160.0)).child("PROCESS"))
                .child(div().flex_1().child("COMMAND"))
                .child(div().w(px(160.0)).child("ACTIONS")),
        );

    if filtered.is_empty() {
        return table.child(ui_empty_state(
            "No matching listening ports",
            "Switch protocol filter to All or clear the search box.",
            theme,
        ));
    }

    for (idx, entry) in filtered.into_iter().enumerate() {
        let proc_name = entry
            .process_name
            .clone()
            .unwrap_or_else(|| "system".to_string());
        let mut actions = div().flex().items_center().gap(px(SPACE_XS)).w(px(160.0));
        if entry.protocol.starts_with("TCP") {
            let host = if entry.address == "0.0.0.0" || entry.address == "::" {
                "127.0.0.1".to_string()
            } else if entry.address.contains(':') {
                format!("[{}]", entry.address)
            } else {
                entry.address.clone()
            };
            let url = format!("http://{host}:{}", entry.port);
            actions = actions.child(ui_button(
                format!("pt-open-{idx}"),
                "Open",
                ButtonTone::Secondary,
                true,
                theme,
                cx.listener(move |this, _, _, cx| {
                    if let Err(err) = open_external_url(&url) {
                        this.status_note = err.to_string();
                        cx.notify();
                    }
                }),
            ));
        }
        if let Some(pid) = entry.pid {
            let port = entry.port;
            let pname = proc_name.clone();
            let start_ticks = entry.process_start_ticks;
            actions = actions.child(ui_button(
                format!("pt-kill-{idx}"),
                format!("Kill {pid}"),
                ButtonTone::Danger,
                true,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.request_kill_pid(pid, port, pname.clone(), start_ticks, cx);
                }),
            ));
        }
        table = table.child(
            div()
                .flex()
                .items_center()
                .px(px(SPACE_MD))
                .py(px(SPACE_SM))
                .border_b_1()
                .border_color(theme.border_subtle)
                .text_size(px(FONT_SIZE_SMALL))
                .child(
                    div()
                        .w(px(80.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.accent_cyan)
                        .child(entry.port.to_string()),
                )
                .child(
                    div()
                        .w(px(80.0))
                        .text_color(theme.text_muted)
                        .child(entry.protocol),
                )
                .child(
                    div()
                        .w(px(150.0))
                        .text_color(theme.text_primary)
                        .child(entry.address),
                )
                .child(
                    div()
                        .w(px(90.0))
                        .text_color(theme.text_dim)
                        .child(entry.pid.map_or_else(|| "—".to_string(), |p| p.to_string())),
                )
                .child(
                    div()
                        .w(px(160.0))
                        .text_color(theme.text_primary)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(proc_name),
                )
                .child(
                    div()
                        .flex_1()
                        .text_color(theme.text_muted)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(entry.command_line.unwrap_or_else(|| "—".to_string())),
                )
                .child(actions),
        );
    }
    table
}

pub(crate) fn render_proto_filters(
    active: ProtoFilter,
    theme: &ThemeTokens,
    cx: &mut Context<PortsView>,
) -> impl IntoElement {
    let mut row = div().flex().items_center().gap(px(SPACE_SM));
    for (id, label, target) in [
        ("pt-all", "All", ProtoFilter::All),
        ("pt-tcp", "TCP", ProtoFilter::Tcp),
        ("pt-udp", "UDP", ProtoFilter::Udp),
    ] {
        row = row.child(ui_button(
            id,
            label,
            if active == target {
                ButtonTone::Primary
            } else {
                ButtonTone::Secondary
            },
            false,
            theme,
            cx.listener(move |t, _, _, cx| {
                t.filter = target;
                cx.notify();
            }),
        ));
    }
    row
}

pub(crate) fn matches_port(filter: ProtoFilter, e: &PortEntry, query: &str) -> bool {
    let proto_ok = match filter {
        ProtoFilter::All => true,
        ProtoFilter::Tcp => e.protocol.starts_with("TCP"),
        ProtoFilter::Udp => e.protocol.starts_with("UDP"),
    };
    if !proto_ok {
        return false;
    }
    if query.is_empty() {
        return true;
    }
    let hay = format!(
        "{} {} {} {} {} {}",
        e.port,
        e.protocol,
        e.address,
        e.pid.map_or(String::new(), |p| p.to_string()),
        e.process_name.as_deref().unwrap_or(""),
        e.command_line.as_deref().unwrap_or("")
    )
    .to_ascii_lowercase();
    hay.contains(query)
}
