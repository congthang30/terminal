use ct_core::context::{
    AgentTask, CreateTaskInput, DEFAULT_TASK_OFFER_TTL_MS, TaskPriority, TaskStatus,
};
use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_LG, SPACE_MD, SPACE_SM, SPACE_XS,
    ThemeTokens,
};
use crate::views::context_render::ctx_btn;
use crate::views::context_view::ContextPanelView;

impl ContextPanelView {
    pub fn submit_new_handoff_task(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread before creating a task offer.".into());
            cx.notify();
            return;
        };
        let target = self.inbox_target_input.read(cx).value().trim().to_string();
        let desc = self.inbox_desc_input.read(cx).value().trim().to_string();
        if target.is_empty() || desc.is_empty() {
            self.error_notice = Some("Target agent and task description are required.".into());
            cx.notify();
            return;
        }
        let pinned = self
            .selected_entry
            .as_ref()
            .map(|e| vec![e.meta.entry_ref.clone()])
            .unwrap_or_default();
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    store
                        .create_task_draft(CreateTaskInput {
                            thread_id: tid,
                            parent_task_id: None,
                            dedupe_key: None,
                            source_principal: "human-ui".into(),
                            target_principal: target,
                            target_instance: None,
                            description: desc,
                            priority: TaskPriority::Normal,
                            context_refs: pinned,
                            artifact_refs: Vec::new(),
                            expected_output: None,
                            acceptance_criteria: None,
                            offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
                        })
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(task) => {
                        v.inbox_target_input.update(cx, |f, cx| f.clear(cx));
                        v.inbox_desc_input.update(cx, |f, cx| f.clear(cx));
                        v.status_notice = Some(format!("Created draft handoff {}", task.id));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "create task callback dropped");
            }
        })
        .detach();
    }

    pub fn dispatch_handoff_task(&mut self, task_id: String, rev: i64, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let actor = self.human_actor();
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    store
                        .dispatch_task(&actor, &task_id, rev)
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(t) => {
                        v.status_notice = Some(format!("Dispatched {} → Pending", t.id));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "dispatch task callback dropped");
            }
        })
        .detach();
    }

    pub fn verify_handoff_task(
        &mut self,
        task_id: String,
        rev: i64,
        approved: bool,
        cx: &mut Context<Self>,
    ) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let actor = self.human_actor();
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    store
                        .verify_task(&actor, &task_id, rev, approved, None)
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(t) => {
                        v.status_notice = Some(format!("Task {} → {}", t.id, t.status.as_str()));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "verify task callback dropped");
            }
        })
        .detach();
    }
}

pub(crate) fn render_inbox_panel(
    view: &ContextPanelView,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let mut rows = div()
        .flex()
        .flex_col()
        .gap(px(SPACE_XS))
        .flex_1()
        .overflow_hidden();
    if view.tasks.is_empty() {
        rows = rows.child(
            div()
                .text_size(px(FONT_SIZE_SMALL))
                .text_color(theme.text_dim)
                .child("No agent handoff tasks in selected thread."),
        );
    } else {
        for task in &view.tasks {
            rows = rows.child(render_task_row(task, theme, cx));
        }
    }

    div()
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(SPACE_MD))
        .p(px(SPACE_LG))
        .child(
            div()
                .text_size(px(FONT_SIZE_STATUS))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme.text_primary)
                .child("Agent Handoff Inbox (Assisted — Never Auto-Executes PTY Commands)"),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(SPACE_SM))
                .child(div().w(px(200.0)).child(view.inbox_target_input.clone()))
                .child(div().flex_1().child(view.inbox_desc_input.clone()))
                .child(ctx_btn(
                    "ctx-inbox-create",
                    "+ Create Draft",
                    true,
                    theme,
                    cx.listener(|this, _, _, cx| this.submit_new_handoff_task(cx)),
                )),
        )
        .child(rows)
}

fn render_task_row(
    task: &AgentTask,
    theme: &ThemeTokens,
    cx: &mut Context<ContextPanelView>,
) -> impl IntoElement + use<> {
    let tid = task.id.clone();
    let rev = task.revision;
    let mut actions = div().flex().items_center().gap(px(SPACE_XS));
    if task.status == TaskStatus::Draft {
        let id_c = tid.clone();
        actions = actions.child(ctx_btn(
            format!("tsk-disp-{}", task.id),
            "Dispatch",
            true,
            theme,
            cx.listener(move |this, _, _, cx| this.dispatch_handoff_task(id_c.clone(), rev, cx)),
        ));
    } else if task.status == TaskStatus::Completed {
        let id_v = tid.clone();
        let id_d = tid;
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

    div()
        .id(SharedString::from(format!("tsk-row-{}", task.id)))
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
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme.text_primary)
                        .child(format!(
                            "[{}] {} → {}: {}",
                            task.status.as_str(),
                            task.source_principal,
                            task.target_principal,
                            task.description
                        )),
                )
                .child(
                    div()
                        .text_size(px(FONT_SIZE_SMALL))
                        .text_color(theme.text_dim)
                        .child(format!(
                            "id={} · rev={} · hop={} · refs={}",
                            task.id,
                            task.revision,
                            task.hop_depth,
                            task.context_refs.len()
                        )),
                ),
        )
        .child(actions)
}
