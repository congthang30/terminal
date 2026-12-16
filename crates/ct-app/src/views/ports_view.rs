use std::time::Duration;

use ct_core::views::ports::{PortEntry, kill_process_by_pid, list_listening_ports};
use gpui::{Context, Entity, FontWeight, Window, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_PANEL, SEARCH_INPUT_WIDTH, SPACE_MD, SPACE_SM,
    ThemeTokens,
};
use crate::views::ports_render::{port_filter_btn, render_ports_table};
use crate::views::text_field::InlineTextField;

const REFRESH_SECS: u64 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProtoFilter {
    All,
    Tcp,
    Udp,
}

pub struct PortsView {
    entries: Vec<PortEntry>,
    filter: ProtoFilter,
    pub(crate) status_note: String,
    is_visible: bool,
    search_input: Entity<InlineTextField>,
    theme: ThemeTokens,
}

impl PortsView {
    pub fn new(theme: ThemeTokens, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| {
            InlineTextField::new(
                "ports-search",
                "Filter port, PID, process…",
                theme.clone(),
                None,
                None,
                cx,
            )
        });
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_secs(REFRESH_SECS))
                    .await;
                let keep = this.update(cx, |view, cx| {
                    if view.is_visible {
                        view.refresh(cx);
                    }
                });
                if keep.is_err() {
                    break;
                }
            }
        })
        .detach();

        Self {
            entries: Vec::new(),
            filter: ProtoFilter::All,
            status_note: String::new(),
            is_visible: false,
            search_input,
            theme,
        }
    }

    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.is_visible = visible;
        if visible {
            self.refresh(cx);
        }
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        self.search_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { list_listening_ports() })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(list) => {
                    view.entries = list;
                    view.status_note.clear();
                    cx.notify();
                }
                Err(err) => {
                    view.status_note = format!("Error: {err}");
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "ports list update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn kill_pid(&mut self, pid: u32, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { kill_process_by_pid(pid) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(()) => {
                    view.status_note = format!("Sent SIGTERM to PID {pid}");
                    view.refresh(cx);
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "ports kill update dropped");
            }
        })
        .detach();
    }

    fn matches(&self, e: &PortEntry, query: &str) -> bool {
        let proto_ok = match self.filter {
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
}

impl Render for PortsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self
            .search_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let theme = &self.theme;
        let filtered: Vec<PortEntry> = self
            .entries
            .iter()
            .filter(|e| self.matches(e, &query))
            .cloned()
            .collect();

        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(SPACE_MD))
            .py(px(SPACE_SM))
            .border_b_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_pane_header)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_MD))
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_STATUS))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.accent_cyan)
                            .child("Listening Ports"),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_muted)
                            .child(format!(
                                "{} / {} listening",
                                filtered.len(),
                                self.entries.len()
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_dim)
                            .child(self.status_note.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_SM))
                    .child(port_filter_btn(
                        "pt-all",
                        "All",
                        self.filter == ProtoFilter::All,
                        theme,
                        cx.listener(|t, _, _, cx| {
                            t.filter = ProtoFilter::All;
                            cx.notify();
                        }),
                    ))
                    .child(port_filter_btn(
                        "pt-tcp",
                        "TCP",
                        self.filter == ProtoFilter::Tcp,
                        theme,
                        cx.listener(|t, _, _, cx| {
                            t.filter = ProtoFilter::Tcp;
                            cx.notify();
                        }),
                    ))
                    .child(port_filter_btn(
                        "pt-udp",
                        "UDP",
                        self.filter == ProtoFilter::Udp,
                        theme,
                        cx.listener(|t, _, _, cx| {
                            t.filter = ProtoFilter::Udp;
                            cx.notify();
                        }),
                    ))
                    .child(
                        div()
                            .w(px(SEARCH_INPUT_WIDTH))
                            .child(self.search_input.clone()),
                    )
                    .child(port_filter_btn(
                        "pt-ref",
                        "Refresh",
                        false,
                        theme,
                        cx.listener(|t, _, _, cx| t.refresh(cx)),
                    )),
            );

        div()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS_PANEL))
            .border_1()
            .border_color(theme.border_unfocused)
            .bg(theme.bg_window)
            .overflow_hidden()
            .child(toolbar)
            .child(render_ports_table(filtered, theme, cx))
    }
}
