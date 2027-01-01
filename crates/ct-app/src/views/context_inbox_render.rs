use crate::theme::ui_px as px;
use ct_core::context::{AgentTask, TaskStatus};
use gpui::{Context, FontWeight, SharedString, div, prelude::*};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
    ThemeTokens,
};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

pub(crate) fn render_inbox_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let targets = view.eligible_handoff_targets();
    let mut target_bar = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(SPACE_XS))
        .child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child("Target Agent:"),
        );
    if targets.is_empty() {
        target_bar = target_bar.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No authorized Read+Write agents on this thread yet (grant in Access tab)."),
        );
    } else {
        for target in &targets {
            let principal = target.principal.clone();
            let active = view.selected_handoff_target.as_deref() == Some(principal.as_str());
            let label = format!(
                "{} ({} · {} · {})",
                target.display_name, target.provider_label, target.status_label, target.scope_label
            );
            target_bar = target_bar.child(ctx_btn(
                format!("ctx-target-{}", target.principal),
                label,
                active,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.selected_handoff_target = Some(principal.clone());
                    cx.notify();
                }),
            ));
        }
    }

    let mut rows = div()
        .id("ctx-inbox-scroll")
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .flex_1()
        .min_h_0()
        .overflow_y_scroll();
    if view.tasks.is_empty() {
        rows = rows.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No agent handoff tasks in selected thread."),
        );
    } else {
        for task in &view.tasks {
            let friendly = targets
                .iter()
                .find(|t| t.principal == task.target_principal)
                .map(|t| t.display_name.clone())
                .unwrap_or_else(|| task.target_principal.clone());
            rows = rows.child(render_task_row(task, &friendly, theme, cx));
        }
    }

    let header = div()
        .text_size(px(FONT_SIZE_STATUS))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.text_primary)
        .child("Agent Handoff Inbox (Verified Targets · Agents Accept/Complete via MCP)");
    let form = div()
        .flex()
        .items_center()
        .gap(px(SPACE_SM))
        .child(div().flex_1().child(view.inbox_desc_input.clone()))
        .child(
            div()
                .w(px(220.0))
                .child(view.inbox_expected_output_input.clone()),
        )
        .child(ctx_btn(
            "ctx-inbox-create",
            "+ Create Handoff",
            true,
            theme,
            cx.listener(|this, _, _, cx| this.submit_new_handoff_task(cx)),
        ));
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .gap(px(SPACE_MD))
        .p(px(SPACE_LG))
        .child(header)
        .child(target_bar)
        .child(form)
        .child(rows)
}

fn render_task_row(
    task: &AgentTask,
    friendly_target: &str,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let tid = task.id.clone();
    let rev = task.revision;
    let mut actions = div().flex().flex_wrap().items_center().gap(px(SPACE_XS));

    if task.status == TaskStatus::Draft {
        let id_c = tid.clone();
        actions = actions.child(ctx_btn(
            format!("tsk-disp-{}", task.id),
            "Dispatch",
            true,
            theme,
            cx.listener(move |this, _, _, cx| this.dispatch_handoff_task(id_c.clone(), rev, cx)),
        ));
    }
    if matches!(task.status, TaskStatus::Accepted | TaskStatus::Working) {
        let id_b = tid.clone();
        actions = actions.child(ctx_btn(
            format!("tsk-blk-{}", task.id),
            "Pause/Block",
            false,
            theme,
            cx.listener(move |this, _, _, cx| this.block_handoff_task_human(id_b.clone(), cx)),
        ));
    }
    if let Some(ref res_id) = task.result_entry_id {
        let rid = res_id.clone();
        actions = actions.child(ctx_btn(
            format!("tsk-view-{}", task.id),
            "View Result",
            false,
            theme,
            cx.listener(move |this, _, _, cx| this.inspect_task_result(rid.clone(), cx)),
        ));
    }
    if task.status == TaskStatus::Completed {
        let (id_v, id_d) = (tid.clone(), tid.clone());
        actions = actions
            .child(ctx_btn(
                format!("tsk-ver-{}", task.id),
                "Verify",
                true,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.verify_handoff_task(id_v.clone(), rev, true, cx)
                }),
            ))
            .child(ctx_btn(
                format!("tsk-dis-{}", task.id),
                "Dispute",
                false,
                theme,
                cx.listener(move |this, _, _, cx| {
                    this.verify_handoff_task(id_d.clone(), rev, false, cx)
                }),
            ));
    }
    if matches!(
        task.status,
        TaskStatus::Rejected | TaskStatus::Failed | TaskStatus::Expired | TaskStatus::Disputed
    ) {
        let task_clone = task.clone();
        actions = actions.child(ctx_btn(
            format!("tsk-retry-{}", task.id),
            "Retry Draft",
            false,
            theme,
            cx.listener(move |this, _, _, cx| this.retry_handoff_task_draft(&task_clone, cx)),
        ));
    }
    if task.status.can_transition_to(TaskStatus::Cancelled) {
        let id_x = tid;
        actions = actions.child(ctx_btn(
            format!("tsk-can-{}", task.id),
            "Cancel",
            false,
            theme,
            cx.listener(move |this, _, _, cx| this.cancel_handoff_task(id_x.clone(), rev, cx)),
        ));
    }

    div()
        .id(SharedString::from(format!("tsk-row-{}", task.id)))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(SPACE_SM))
        .p(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .border_1()
        .border_color(theme.border_subtle)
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
                            "[{}] {} → {friendly_target}: {}",
                            task.status.as_str(),
                            task.source_principal,
                            task.description
                        )),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_dim)
                        .child(format!(
                            "rev={} · fence={} · hop={} · refs={}",
                            task.revision,
                            task.active_fencing_token,
                            task.hop_depth,
                            task.context_refs.len()
                        )),
                ),
        )
        .child(actions)
}
