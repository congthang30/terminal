use std::sync::Arc;

use ct_core::context::{
    AgentTask, CreateTaskInput, DEFAULT_TASK_OFFER_TTL_MS, EntryId, EntryRef, TaskPriority,
    ThreadId,
};
use gpui::Context;

use crate::views::context_state::{EligibleHandoffTarget, eligible_handoff_targets_for_thread};
use crate::views::context_view::{AdvancedSubPanel, ContextPanelView, ContextSubPanel};

impl ContextPanelView {
    pub(crate) fn eligible_handoff_targets(&self) -> Vec<EligibleHandoffTarget> {
        let Some(ref tid) = self.selected_thread_id else {
            return Vec::new();
        };
        eligible_handoff_targets_for_thread(tid, &self.grants, &self.live_connections)
    }

    pub(crate) fn reconcile_selected_handoff_target(&mut self) {
        let targets = self.eligible_handoff_targets();
        let still_valid = self
            .selected_handoff_target
            .as_deref()
            .is_some_and(|p| targets.iter().any(|t| t.principal == p));
        if !still_valid {
            self.selected_handoff_target = targets.first().map(|t| t.principal.clone());
        }
    }

    pub fn submit_new_handoff_task(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread before creating a task offer.".into());
            cx.notify();
            return;
        };
        let Some(target) = self.selected_handoff_target.clone() else {
            self.error_notice = Some(
                "Select a verified Read+Write target agent (authorize one in Access tab first)."
                    .into(),
            );
            cx.notify();
            return;
        };
        let desc = self.inbox_desc_input.read(cx).value().trim().to_string();
        if desc.is_empty() {
            self.error_notice = Some("Task description is required.".into());
            cx.notify();
            return;
        }
        let expected_raw = self
            .inbox_expected_output_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let expected_output = (!expected_raw.is_empty()).then_some(expected_raw);
        let pinned = self
            .selected_entry
            .as_ref()
            .map(|e| vec![e.meta.entry_ref.clone()])
            .unwrap_or_default();
        self.create_handoff_draft_async(
            ws_id,
            path,
            tid,
            target,
            desc,
            expected_output,
            pinned,
            true,
            cx,
        );
    }

    pub fn retry_handoff_task_draft(&mut self, task: &AgentTask, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let target = self
            .selected_handoff_target
            .clone()
            .unwrap_or_else(|| task.target_principal.clone());
        self.create_handoff_draft_async(
            ws_id,
            path,
            tid,
            target,
            task.description.clone(),
            task.expected_output.clone(),
            task.context_refs.clone(),
            false,
            cx,
        );
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "spawns off-UI task draft creation fenced by workspace and thread epoch"
    )]
    fn create_handoff_draft_async(
        &mut self,
        ws_id: ct_core::context::WorkspaceId,
        path: std::path::PathBuf,
        tid: ThreadId,
        target: String,
        desc: String,
        expected_output: Option<String>,
        pinned: Vec<EntryRef>,
        clear_inputs: bool,
        cx: &mut Context<Self>,
    ) {
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 512, move |store| {
                        store.create_task_draft(CreateTaskInput {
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
                            expected_output,
                            acceptance_criteria: None,
                            offer_ttl_ms: DEFAULT_TASK_OFFER_TTL_MS,
                        })
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch {
                    return;
                }
                match res {
                    Ok(task) => {
                        if clear_inputs {
                            v.inbox_desc_input.update(cx, |f, cx| f.clear(cx));
                            v.inbox_expected_output_input
                                .update(cx, |f, cx| f.clear(cx));
                        }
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
        self.run_task_mutation(cx, move |store, actor| {
            store.dispatch_task_verified(&actor, &task_id, rev)
        });
    }

    pub fn block_handoff_task_human(&mut self, task_id: String, cx: &mut Context<Self>) {
        self.run_task_mutation(cx, move |store, actor| {
            store.block_task(actor.principal(), &task_id, "paused by user in CT-Terminal")
        });
    }

    pub fn verify_handoff_task(
        &mut self,
        task_id: String,
        rev: i64,
        approved: bool,
        cx: &mut Context<Self>,
    ) {
        self.run_task_mutation(cx, move |store, actor| {
            store.verify_task(&actor, &task_id, rev, approved, None)
        });
    }

    pub fn cancel_handoff_task(&mut self, task_id: String, rev: i64, cx: &mut Context<Self>) {
        self.run_task_mutation(cx, move |store, actor| {
            store.confirm_cancel_task(&actor, &task_id, rev)
        });
    }

    pub fn inspect_task_result(&mut self, entry_id: String, cx: &mut Context<Self>) {
        let Ok(eid) = EntryId::parse(entry_id) else {
            return;
        };
        let eref = self
            .entries
            .iter()
            .find(|e| e.entry_ref.id == eid)
            .map(|e| e.entry_ref.clone())
            .unwrap_or(EntryRef {
                id: eid,
                version: 1,
            });
        self.sub_panel = ContextSubPanel::Advanced;
        self.advanced_tab = AdvancedSubPanel::Documents;
        self.load_entry_preview_async(eref, cx);
        cx.notify();
    }

    fn run_task_mutation<F>(&mut self, cx: &mut Context<Self>, f: F)
    where
        F: FnOnce(
                &mut ct_core::context::ContextStore,
                ct_core::context::Actor,
            ) -> Result<AgentTask, ct_core::context::ContextError>
            + Send
            + 'static,
    {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let actor = self.human_actor();
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 512, move |store| f(store, actor))
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch {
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
                tracing::debug!(error = %err, "task mutation callback dropped");
            }
        })
        .detach();
    }
}
