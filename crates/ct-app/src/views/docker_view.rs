use std::time::Duration;

use crate::theme::ui_px as px;
use ct_core::views::docker::{
    ContainerAction, DockerContainer, fetch_container_logs, list_containers, run_container_action,
};
use gpui::{Context, Entity, Window, div, prelude::*};

use crate::theme::{FONT_SIZE_SMALL, RADIUS_PANEL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens};
use crate::views::docker_render::{matches_container, render_docker_table, render_docker_toolbar};
use crate::views::primitives::{ButtonTone, ui_button};
use crate::views::text_field::InlineTextField;

const REFRESH_SECS: u64 = 3;
const LOG_TAIL_LINES: u32 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DockerFilter {
    Running,
    All,
    Stopped,
}

pub struct DockerView {
    entries: Vec<DockerContainer>,
    pub(crate) filter: DockerFilter,
    daemon_error: Option<String>,
    status_note: String,
    pub(crate) active_logs: Option<(String, String, String)>,
    is_visible: bool,
    pub(crate) search_input: Entity<InlineTextField>,
    theme: ThemeTokens,
}

impl DockerView {
    pub fn new(theme: ThemeTokens, cx: &mut Context<Self>) -> Self {
        let search_input = cx.new(|cx| {
            InlineTextField::new(
                "docker-search",
                "Filter container, image, port…",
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
                let keep = this.update(cx, |v, cx| {
                    if v.is_visible {
                        v.refresh(cx)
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
            filter: DockerFilter::Running,
            daemon_error: None,
            status_note: String::new(),
            active_logs: None,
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
                .spawn(async move { list_containers() })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                match res {
                    Ok(list) => {
                        v.entries = list;
                        v.daemon_error = None;
                        v.status_note.clear();
                    }
                    Err(e) => {
                        v.entries.clear();
                        v.daemon_error = Some(e.to_string());
                        v.status_note.clear();
                    }
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "docker list update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn trigger_action(
        &mut self,
        id: String,
        name: String,
        action: ContainerAction,
        cx: &mut Context<Self>,
    ) {
        self.status_note = format!("{action:?} {name}…");
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { run_container_action(&id, action) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(()) => {
                    view.status_note = format!("{action:?} {name} done");
                    view.refresh(cx);
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "docker action update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn load_logs(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        self.active_logs = Some((id.clone(), name.clone(), "Loading logs…".to_string()));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    fetch_container_logs(&id, Some(LOG_TAIL_LINES)).map(|out| (id, out))
                })
                .await;
            if let Err(err) = this.update(cx, |view, cx| {
                view.active_logs = Some(match res {
                    Ok((cid, output)) if output.is_empty() => (cid, name, "(no logs)".to_string()),
                    Ok((cid, output)) => (cid, name, output),
                    Err(err) => (String::new(), name, err.to_string()),
                });
                cx.notify();
            }) {
                tracing::debug!(error = %err, "docker logs update dropped");
            }
        })
        .detach();
    }
}

impl Render for DockerView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self
            .search_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        let theme = &self.theme;
        let running = self.entries.iter().filter(|e| e.state == "running").count();
        let filtered: Vec<DockerContainer> = self
            .entries
            .iter()
            .filter(|e| matches_container(self.filter, e, &query))
            .cloned()
            .collect();
        let total_label = if self.daemon_error.is_some() {
            "Daemon unavailable".to_string()
        } else {
            format!("{running} running / {} total", self.entries.len())
        };

        let toolbar = render_docker_toolbar(
            self.filter,
            &total_label,
            &self.status_note,
            self.search_input.clone(),
            theme,
            cx,
        );

        let mut root = div()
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
            .child(render_docker_table(
                filtered,
                self.daemon_error.as_deref(),
                theme,
                cx,
            ));

        if let Some((cid, cname, logs)) = self.active_logs.clone() {
            root = root.child(self.render_logs_drawer(cid, cname, logs, cx));
        }
        root
    }
}

impl DockerView {
    fn render_logs_drawer(
        &self,
        cid: String,
        cname: String,
        logs: String,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = &self.theme;
        let title = format!("Logs · {cname}");
        let btns = div()
            .flex()
            .gap(px(SPACE_XS))
            .child(ui_button(
                "dk-log-ref",
                "Refresh",
                ButtonTone::Secondary,
                true,
                theme,
                cx.listener(move |t, _, _, cx| t.load_logs(cid.clone(), cname.clone(), cx)),
            ))
            .child(ui_button(
                "dk-log-close",
                "Close",
                ButtonTone::Ghost,
                true,
                theme,
                cx.listener(|t, _, _, cx| {
                    t.active_logs = None;
                    cx.notify();
                }),
            ));
        div()
            .flex()
            .flex_col()
            .h(px(220.0))
            .border_t_1()
            .border_color(theme.border_cyan)
            .bg(theme.bg_overlay)
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(SPACE_MD))
                    .py(px(SPACE_XS))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.accent_cyan)
                            .child(title),
                    )
                    .child(btns),
            )
            .child(
                div()
                    .id("dk-logs-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(SPACE_SM))
                    .text_size(px(FONT_SIZE_SMALL))
                    .text_color(theme.text_muted)
                    .child(logs),
            )
    }
}
