use crate::theme::ui_px as px;
use ct_core::views::docker::{ContainerAction, DockerContainer};
use gpui::{Context, Entity, FontWeight, div, prelude::*};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, SEARCH_INPUT_WIDTH, SPACE_MD, SPACE_SM, SPACE_XS,
    ThemeTokens,
};
use crate::views::docker_view::{DockerFilter, DockerView};
use crate::views::primitives::{
    BadgeTone, ButtonTone, NoticeTone, ui_badge, ui_button, ui_empty_state, ui_notice,
};
use crate::views::text_field::InlineTextField;

pub(crate) fn render_docker_toolbar(
    active_filter: DockerFilter,
    total_label: &str,
    status_note: &str,
    search_input: Entity<InlineTextField>,
    theme: &ThemeTokens,
    cx: &mut Context<DockerView>,
) -> impl IntoElement {
    let mut controls = div().flex().items_center().gap(px(SPACE_SM));
    for (id, label, target) in [
        ("dk-run", "Running", DockerFilter::Running),
        ("dk-all", "All", DockerFilter::All),
        ("dk-stop", "Stopped", DockerFilter::Stopped),
    ] {
        controls = controls.child(ui_button(
            id,
            label,
            if active_filter == target {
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
    controls = controls
        .child(div().w(px(SEARCH_INPUT_WIDTH)).child(search_input))
        .child(ui_button(
            "dk-ref",
            "Refresh",
            ButtonTone::Secondary,
            false,
            theme,
            cx.listener(|t, _, _, cx| t.refresh(cx)),
        ));

    let title = div()
        .text_size(px(FONT_SIZE_STATUS))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.accent_cyan)
        .child("Docker Containers");
    let meta = div()
        .text_size(px(FONT_SIZE_SMALL))
        .text_color(theme.text_muted)
        .child(if status_note.is_empty() {
            total_label.to_string()
        } else {
            format!("{total_label} · {status_note}")
        });
    div()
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
                .child(title)
                .child(meta),
        )
        .child(controls)
}

pub(crate) fn render_docker_table(
    filtered: Vec<DockerContainer>,
    daemon_error: Option<&str>,
    theme: &ThemeTokens,
    cx: &mut Context<DockerView>,
) -> impl IntoElement {
    if let Some(err) = daemon_error {
        return div()
            .id("docker-table-scroll")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p(px(SPACE_MD))
            .gap(px(SPACE_SM))
            .child(ui_notice(
                NoticeTone::Error,
                "Docker daemon unavailable",
                err.to_string(),
                theme,
            ))
            .child(div().flex().child(ui_button(
                "dk-retry-daemon",
                "Retry connection",
                ButtonTone::Secondary,
                true,
                theme,
                cx.listener(|t, _, _, cx| t.refresh(cx)),
            )));
    }

    let mut hdr = div()
        .flex()
        .px(px(SPACE_MD))
        .py(px(SPACE_SM))
        .border_b_1()
        .border_color(theme.border_subtle)
        .text_size(px(FONT_SIZE_SMALL))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_dim);
    for (w, label) in [
        (220.0, "NAME"),
        (100.0, "STATE"),
        (220.0, "IMAGE"),
        (180.0, "STATUS"),
    ] {
        hdr = hdr.child(div().w(px(w)).child(label));
    }
    hdr = hdr
        .child(div().flex_1().child("PORTS"))
        .child(div().w(px(220.0)).child("ACTIONS"));
    let mut table = div()
        .id("docker-table-scroll")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(hdr);

    if filtered.is_empty() {
        return table.child(ui_empty_state(
            "No matching containers",
            "Switch to All or clear the search filter to see stopped containers.",
            theme,
        ));
    }

    for (idx, c) in filtered.into_iter().enumerate() {
        let is_running = c.state == "running";
        let actions = render_container_actions(idx, &c, is_running, theme, cx);
        let state_tone = if is_running {
            BadgeTone::Ready
        } else {
            BadgeTone::Neutral
        };
        table = table.child(
            div()
                .flex()
                .items_center()
                .px(px(SPACE_MD))
                .py(px(SPACE_SM))
                .border_b_1()
                .border_color(theme.border_subtle)
                .text_size(px(FONT_SIZE_SMALL))
                .child(cell_w(220.0, theme.text_primary, c.name))
                .child(
                    div()
                        .w(px(100.0))
                        .child(ui_badge(c.state, state_tone, theme)),
                )
                .child(cell_w(220.0, theme.text_muted, c.image))
                .child(cell_w(180.0, theme.text_dim, c.status))
                .child(
                    div()
                        .flex_1()
                        .text_color(theme.text_muted)
                        .overflow_hidden()
                        .child(c.ports),
                )
                .child(actions),
        );
    }
    table
}

fn render_container_actions(
    idx: usize,
    c: &DockerContainer,
    is_running: bool,
    theme: &ThemeTokens,
    cx: &mut Context<DockerView>,
) -> gpui::Div {
    let mut row = div().flex().items_center().gap(px(SPACE_XS)).w(px(220.0));
    let pairs: &[(&str, &str, ButtonTone, ContainerAction)] = if is_running {
        &[
            ("stop", "Stop", ButtonTone::Secondary, ContainerAction::Stop),
            (
                "rst",
                "Restart",
                ButtonTone::Secondary,
                ContainerAction::Restart,
            ),
        ]
    } else {
        &[(
            "start",
            "Start",
            ButtonTone::Primary,
            ContainerAction::Start,
        )]
    };
    for &(slug, label, tone, act) in pairs {
        let (id, name) = (c.id.clone(), c.name.clone());
        row = row.child(ui_button(
            format!("dk-{slug}-{idx}"),
            label,
            tone,
            true,
            theme,
            cx.listener(move |t, _, _, cx| t.trigger_action(id.clone(), name.clone(), act, cx)),
        ));
    }
    let (id, name) = (c.id.clone(), c.name.clone());
    row.child(ui_button(
        format!("dk-logs-{idx}"),
        "Logs",
        ButtonTone::Secondary,
        true,
        theme,
        cx.listener(move |t, _, _, cx| t.load_logs(id.clone(), name.clone(), cx)),
    ))
}

fn cell_w(width: f32, color: gpui::Hsla, text: String) -> gpui::Div {
    div()
        .w(px(width))
        .text_color(color)
        .overflow_hidden()
        .whitespace_nowrap()
        .child(text)
}

pub(crate) fn matches_container(filter: DockerFilter, c: &DockerContainer, query: &str) -> bool {
    let state_ok = match filter {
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
