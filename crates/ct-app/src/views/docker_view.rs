use std::time::Duration;

use ct_core::views::docker::{
    ContainerAction, DockerContainer, fetch_container_logs, list_containers, run_container_action,
};
use gpui::{Context, Entity, FontWeight, Window, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_PANEL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens,
};
use crate::views::docker_render::{docker_filter_btn, render_docker_table, render_logs_drawer};
use crate::views::text_field::InlineTextField;

const REFRESH_SECS: u64 = 3;
const LOG_TAIL_LINES: u32 = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DockerFilter {
    Running,
    All,
    Stopped,
}

pub struct DockerView {
    entries: Vec<DockerContainer>,
    filter: DockerFilter,
    status_note: String,
    pub(crate) active_logs: Option<(String, String, String)>,
    is_visible: bool,
    search_input: Entity<InlineTextField>,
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
                        v.status_note.clear();
                    }
                    Err(e) => v.status_note = format!("Docker: {e}"),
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

    fn matches(&self, c: &DockerContainer, query: &str) -> bool {
        let state_ok = match self.filter {
            DockerFilter::Running => c.state == "running",
            DockerFilter::Stopped => c.state != "running",
            DockerFilter::All => true,
        };
        if !state_ok || query.is_empty() {
            return state_ok;
        }
        let hay = format!(
            "{} {} {} {}",
            c.name,
            c.image,
            c.ports,
            c.project.as_deref().unwrap_or("")
        );
        hay.to_ascii_lowercase().contains(query)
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
            .filter(|e| self.matches(e, &query))
            .cloned()
            .collect();
        let total_label = format!("{running} running / {} total", self.entries.len());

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
                            .child("Docker Containers"),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_muted)
                            .child(total_label),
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
                    .gap(px(SPACE_XS))
                    .child(docker_filter_btn(
                        "dk-run",
                        "Running",
                        self.filter == DockerFilter::Running,
                        theme,
                        cx.listener(|t, _, _, cx| {
                            t.filter = DockerFilter::Running;
                            cx.notify();
                        }),
                    ))
                    .child(docker_filter_btn(
                        "dk-all",
                        "All",
                        self.filter == DockerFilter::All,
                        theme,
                        cx.listener(|t, _, _, cx| {
                            t.filter = DockerFilter::All;
                            cx.notify();
                        }),
                    ))
                    .child(docker_filter_btn(
                        "dk-stop",
                        "Stopped",
                        self.filter == DockerFilter::Stopped,
                        theme,
                        cx.listener(|t, _, _, cx| {
                            t.filter = DockerFilter::Stopped;
                            cx.notify();
                        }),
                    ))
                    .child(div().w(px(200.0)).child(self.search_input.clone()))
                    .child(docker_filter_btn(
                        "dk-ref",
                        "Refresh",
                        false,
                        theme,
                        cx.listener(|t, _, _, cx| t.refresh(cx)),
                    )),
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
            .child(render_docker_table(filtered, theme, cx));

        if let Some((cid, cname, logs)) = self.active_logs.clone() {
            root = root.child(render_logs_drawer(cid, cname, logs, theme, cx));
        }
        root
    }
}
