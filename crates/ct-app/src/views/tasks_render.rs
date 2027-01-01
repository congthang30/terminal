use crate::theme::ui_px as px;
use ct_core::views::tasks::{ProjectTask, TaskSource};
use gpui::{Context, FontWeight, MouseButton, SharedString, div, prelude::*};

use crate::theme::{
    FONT_SIZE_PROFILE, FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, RADIUS_PANEL, SPACE_LG,
    SPACE_MD, SPACE_SM, SPACE_XS, STATUS_DOT_SIZE, ThemeTokens,
};
use crate::views::primitives::{NoticeTone, ui_notice};
use crate::views::tasks_output::{pill_btn, render_output_panel};
use crate::views::tasks_view::{TaskRunState, TasksView};

const SOURCE_FILTERS: &[(Option<TaskSource>, &str)] = &[
    (None, "All"),
    (Some(TaskSource::Npm), "package.json"),
    (Some(TaskSource::Make), "Makefile"),
    (Some(TaskSource::Just), "justfile"),
    (Some(TaskSource::Cargo), "Cargo"),
    (Some(TaskSource::Script), "scripts"),
];

pub(crate) fn render_tasks_view(view: &TasksView, cx: &mut Context<TasksView>) -> impl IntoElement {
    let theme = &view.theme;
    let header = render_header(view, theme, cx);
    let list_col = render_task_list(view, theme, cx);
    let output_col = render_output_panel(view, theme);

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
        .child(header);
    if let Some(ref err) = view.error_message {
        root = root.child(div().px(px(SPACE_MD)).pt(px(SPACE_SM)).child(ui_notice(
            NoticeTone::Error,
            "Task action failed",
            err.clone(),
            theme,
        )));
    } else if let Some(ok) = view.active_status_notice() {
        root = root.child(
            div()
                .px(px(SPACE_LG))
                .py(px(SPACE_XS))
                .border_b_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_success_surface)
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.status_ready)
                .child(ok.to_string()),
        );
    }
    root.child(
        div()
            .flex()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(list_col)
            .child(output_col),
    )
}

fn render_header(
    view: &TasksView,
    theme: &ThemeTokens,
    cx: &mut Context<TasksView>,
) -> impl IntoElement + use<> {
    let mut pills = div().flex().items_center().gap(px(4.0));
    for &(src, label) in SOURCE_FILTERS {
        let active = view.source_filter == src;
        pills = pills.child(pill_btn(
            SharedString::from(format!("tasks-src-{label}")),
            label,
            active,
            theme,
            cx.listener(move |this, _, _, cx| {
                this.source_filter = src;
                cx.notify();
            }),
        ));
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .px(px(SPACE_LG))
        .py(px(SPACE_MD))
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
                        .text_size(px(FONT_SIZE_PROFILE))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child("Tasks"),
                )
                .child(pills),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(div().w(px(200.0)).child(view.search_input.clone()))
                .child(pill_btn(
                    "tasks-rescan",
                    "Rescan",
                    false,
                    theme,
                    cx.listener(|this, _, _, cx| this.rescan(cx)),
                )),
        )
}

fn render_task_list(
    view: &TasksView,
    theme: &ThemeTokens,
    cx: &mut Context<TasksView>,
) -> impl IntoElement + use<> {
    let tasks = view.visible_tasks(cx);
    let mut col = div().flex().flex_col().gap(px(SPACE_XS)).p(px(SPACE_SM));
    if tasks.is_empty() {
        col = col.child(
            div()
                .p(px(SPACE_MD))
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child(if view.is_scanning {
                    "Scanning workspace for tasks…"
                } else {
                    "No tasks found (package.json, Makefile, justfile, Cargo.toml, scripts/*.sh)."
                }),
        );
    }
    for (idx, task) in tasks.into_iter().enumerate() {
        let selected = view.selected_task_id.as_deref() == Some(task.id.as_str());
        let state = view.runs.get(&task.id);
        col = col.child(render_task_row(idx, task, selected, state, theme, cx));
    }

    div()
        .id("tasks-list-scroll")
        .w(px(420.0))
        .min_w(px(320.0))
        .h_full()
        .border_r_1()
        .border_color(theme.border_subtle)
        .overflow_y_scroll()
        .child(col)
}

fn render_task_row(
    idx: usize,
    task: &ProjectTask,
    selected: bool,
    state: Option<&TaskRunState>,
    theme: &ThemeTokens,
    cx: &mut Context<TasksView>,
) -> impl IntoElement + use<> {
    let is_running = matches!(state, Some(TaskRunState::Running { .. }));
    let dot_color = match state {
        Some(TaskRunState::Running { .. }) => theme.status_busy,
        Some(TaskRunState::Finished(res)) if res.is_success() => theme.status_ready,
        Some(TaskRunState::Finished(_) | TaskRunState::FailedStart(_)) => theme.status_error,
        None => theme.text_dim,
    };
    let select_id = task.id.clone();
    let run_task = task.clone();
    let stop_id = task.id.clone();
    let send_cmd = task.display_command.clone();

    div()
        .id(SharedString::from(format!("task-row-{idx}")))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(SPACE_SM))
        .px(px(SPACE_SM))
        .py(px(6.0))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(if selected {
            theme.border_focused
        } else {
            theme.border_subtle
        })
        .bg(if selected {
            theme.bg_active_surface
        } else {
            theme.bg_overlay
        })
        .cursor_pointer()
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.selected_task_id = Some(select_id.clone());
                cx.notify();
            }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(2.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(
                            div()
                                .w(px(STATUS_DOT_SIZE))
                                .h(px(STATUS_DOT_SIZE))
                                .rounded_full()
                                .bg(dot_color),
                        )
                        .child(
                            div()
                                .text_size(px(FONT_SIZE_STATUS))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme.text_primary)
                                .child(task.name.clone()),
                        )
                        .child(
                            div()
                                .text_size(px(FONT_SIZE_SMALL))
                                .text_color(theme.accent_cyan)
                                .child(format!("[{}]", task.source.label())),
                        ),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_muted)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(task.display_command.clone()),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .flex_shrink_0()
                .child(pill_btn(
                    SharedString::from(format!("task-send-{idx}")),
                    "→ Pane",
                    false,
                    theme,
                    cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.send_task_to_pane(send_cmd.clone(), window, cx);
                    }),
                ))
                .child(pill_btn(
                    SharedString::from(format!("task-run-{idx}")),
                    if is_running { "Stop" } else { "Run" },
                    !is_running,
                    theme,
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        if is_running {
                            this.stop_task(&stop_id, cx);
                        } else {
                            this.run_task(run_task.clone(), cx);
                        }
                    }),
                )),
        )
}
