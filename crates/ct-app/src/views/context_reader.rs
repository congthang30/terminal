use crate::theme::ui_px as px;
use ct_core::context::ContextClock;
use ct_core::shared_runtime::AgentInstanceRecord;
use gpui::{Context, div, prelude::*};

use crate::theme::{CONTROL_HEIGHT, FONT_SIZE_SMALL, SPACE_SM, ThemeTokens};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_agent_selector_row(
    view: &ContextPanelView,
    id_prefix: &'static str,
    label: &'static str,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let state = &view.runtime_state;
    let selected = state
        .agents
        .iter()
        .find(|agent| Some(&agent.instance_id) == state.selected_inspect_agent_id.as_ref());
    let mut panel = div().flex().flex_col().flex_shrink_0().gap(px(SPACE_SM));
    if state.agents.is_empty() {
        return panel.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_muted)
                .child(if state.is_loading {
                    "Loading agents…"
                } else {
                    "Launch an agent in Home to get started."
                }),
        );
    }
    panel = panel.child(reader_header(view, selected, label, theme, cx));
    if view.show_agent_choices {
        panel = panel.child(reader_list(view, id_prefix, theme, cx));
    }
    panel
}

fn reader_header(
    view: &ContextPanelView,
    selected: Option<&AgentInstanceRecord>,
    label: &'static str,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut row = div().flex().items_center().gap(px(SPACE_SM));
    if selected.is_none() || view.runtime_state.agents.len() > 1 {
        let action = match (view.show_agent_choices, selected.is_some()) {
            (true, _) => "Close list",
            (false, true) => "Change agent",
            (false, false) => "Choose agent",
        };
        row = row.child(ctx_btn(
            "rt-change-agent",
            action,
            view.show_agent_choices,
            theme,
            cx.listener(|this, _, _, cx| {
                this.show_agent_choices = !this.show_agent_choices;
                cx.notify();
            }),
        ));
    }
    let hint = selected.map_or_else(
        || "Select whose conversations you want to see.".to_string(),
        |agent| format!("{label} {}", reader_label(agent)),
    );
    row.child(
        div()
            .text_size(px(FONT_SIZE_SMALL))
            .text_color(theme.text_muted)
            .child(hint),
    )
}

fn reader_list(
    view: &ContextPanelView,
    id_prefix: &str,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let state = &view.runtime_state;
    let now = ContextClock::System.now_ms();
    let mut list = div()
        .id("rt-reader-list")
        .flex()
        .flex_col()
        .max_h(px(CONTROL_HEIGHT * 5.0))
        .overflow_y_scroll();
    for agent in &state.agents {
        let id = agent.instance_id.clone();
        let selected = state.selected_inspect_agent_id.as_ref() == Some(&id);
        let age = last_seen(now.saturating_sub(agent.last_seen_at));
        let name = format!("{} · last seen {age}", reader_label(agent));
        list = list.child(div().flex_shrink_0().h(px(CONTROL_HEIGHT)).child(ctx_btn(
            format!("{id_prefix}-{}", id.as_str()),
            name,
            selected,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.show_agent_choices = false;
                if !selected {
                    this.select_runtime_agent(id.clone(), cx);
                } else {
                    cx.notify();
                }
            }),
        )));
    }
    list
}

fn reader_label(agent: &AgentInstanceRecord) -> String {
    let id = agent.instance_id.as_str();
    let suffix = id.get(id.len().saturating_sub(6)..).unwrap_or(id);
    format!(
        "{} · {} · #{}",
        agent.display_name, agent.terminal_id, suffix
    )
}

fn last_seen(ms: i64) -> String {
    match ms / 60_000 {
        ..=0 => "just now".into(),
        mins @ 1..60 => format!("{mins}m ago"),
        mins @ 60..1440 => format!("{}h ago", mins / 60),
        mins => format!("{}d ago", mins / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::last_seen;

    #[test]
    fn reader_age_handles_clock_skew_and_boundaries() {
        for (minutes, label) in [
            (-2, "just now"),
            (1, "1m ago"),
            (60, "1h ago"),
            (1440, "1d ago"),
        ] {
            assert_eq!(last_seen(minutes * 60_000), label);
        }
    }
}
