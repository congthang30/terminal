use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

const TASK_NOTICE_TTL: Duration = Duration::from_secs(4);

use ct_core::views::tasks::{
    ProjectTask, TaskRunOutcome, TaskSource, discover_workspace_tasks, run_project_task,
    stop_running_task,
};
use gpui::{Context, Entity, Window, prelude::*};

use crate::theme::ThemeTokens;
use crate::views::tasks_render::render_tasks_view;
use crate::views::text_field::InlineTextField;

pub type SendToPaneCallback =
    Arc<dyn Fn(String, &mut Window, &mut gpui::App) -> Result<String, String> + Send + Sync>;

#[derive(Clone)]
pub enum TaskRunState {
    Running { pid: Arc<AtomicU32> },
    Finished(TaskRunOutcome),
    FailedStart(String),
}

pub struct TasksView {
    pub(crate) workspace_root: String,
    pub(crate) tasks: Vec<ProjectTask>,
    pub(crate) source_filter: Option<TaskSource>,
    pub(crate) search_input: Entity<InlineTextField>,
    pub(crate) selected_task_id: Option<String>,
    pub(crate) runs: HashMap<String, TaskRunState>,
    pub(crate) is_scanning: bool,
    pub(crate) status_notice: Option<(String, Instant)>,
    pub(crate) error_message: Option<String>,
    pub(crate) theme: ThemeTokens,
    pub(crate) on_send_to_pane: SendToPaneCallback,
}

impl TasksView {
    pub fn new(
        workspace_root: String,
        theme: ThemeTokens,
        on_send_to_pane: SendToPaneCallback,
        cx: &mut Context<Self>,
    ) -> Self {
        let search_input = cx.new(|cx| {
            InlineTextField::new(
                "tasks-search",
                "Filter tasks…",
                theme.clone(),
                None,
                None,
                cx,
            )
        });
        let mut view = Self {
            workspace_root,
            tasks: Vec::new(),
            source_filter: None,
            search_input,
            selected_task_id: None,
            runs: HashMap::new(),
            is_scanning: false,
            status_notice: None,
            error_message: None,
            theme,
            on_send_to_pane,
        };
        view.rescan(cx);
        view
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        self.search_input.update(cx, |f, cx| f.set_theme(theme, cx));
        cx.notify();
    }

    pub fn set_workspace_root(&mut self, root: String, cx: &mut Context<Self>) {
        self.workspace_root = root;
        self.selected_task_id = None;
        self.runs.clear();
        self.status_notice = None;
        self.error_message = None;
        self.rescan(cx);
    }

    pub(crate) fn active_status_notice(&self) -> Option<&str> {
        active_notice_if_fresh(self.status_notice.as_ref(), Instant::now())
    }

    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        let root = self.workspace_root.clone();
        self.is_scanning = true;
        self.error_message = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { discover_workspace_tasks(&root) })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                v.is_scanning = false;
                match res {
                    Ok(list) => {
                        v.tasks = list;
                        if v.selected_task_id
                            .as_deref()
                            .is_none_or(|id| !v.tasks.iter().any(|t| t.id == id))
                        {
                            v.selected_task_id = v.tasks.first().map(|t| t.id.clone());
                        }
                    }
                    Err(e) => v.error_message = Some(e.to_string()),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "tasks scan dropped");
            }
        })
        .detach();
    }

    pub(crate) fn visible_tasks(&self, cx: &gpui::App) -> Vec<&ProjectTask> {
        let query = self
            .search_input
            .read(cx)
            .value()
            .trim()
            .to_ascii_lowercase();
        self.tasks
            .iter()
            .filter(|t| self.source_filter.is_none_or(|s| t.source == s))
            .filter(|t| {
                query.is_empty()
                    || t.name.to_ascii_lowercase().contains(&query)
                    || t.display_command.to_ascii_lowercase().contains(&query)
            })
            .collect()
    }

    pub(crate) fn selected_task(&self) -> Option<&ProjectTask> {
        let id = self.selected_task_id.as_deref()?;
        self.tasks.iter().find(|t| t.id == id)
    }

    pub(crate) fn run_task(&mut self, task: ProjectTask, cx: &mut Context<Self>) {
        let task_id = task.id.clone();
        if matches!(self.runs.get(&task_id), Some(TaskRunState::Running { .. })) {
            return;
        }
        let pid_slot = Arc::new(AtomicU32::new(0));
        self.selected_task_id = Some(task_id.clone());
        self.runs.insert(
            task_id.clone(),
            TaskRunState::Running {
                pid: Arc::clone(&pid_slot),
            },
        );
        cx.notify();

        let root = self.workspace_root.clone();
        cx.spawn(async move |this, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { run_project_task(&root, &task, Some(pid_slot)) })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                let state = match outcome {
                    Ok(res) => TaskRunState::Finished(res),
                    Err(e) => TaskRunState::FailedStart(e.to_string()),
                };
                v.runs.insert(task_id, state);
                cx.notify();
            }) {
                tracing::debug!(error = %err, "task result dropped");
            }
        })
        .detach();
    }

    pub(crate) fn stop_task(&mut self, task_id: &str, cx: &mut Context<Self>) {
        let Some(TaskRunState::Running { pid }) = self.runs.get(task_id) else {
            return;
        };
        let raw_pid = pid.load(Ordering::Acquire);
        if raw_pid > 1 {
            cx.background_executor()
                .spawn(async move {
                    if let Err(err) = stop_running_task(raw_pid) {
                        tracing::warn!(pid = raw_pid, error = %err, "failed to stop task");
                    }
                })
                .detach();
        }
    }

    pub(crate) fn send_task_to_pane(
        &mut self,
        command: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let cb = Arc::clone(&self.on_send_to_pane);
        match cb(command, window, cx) {
            Ok(target) => {
                self.error_message = None;
                self.status_notice = Some((
                    format!("Pasted command to '{target}' (without Enter)."),
                    Instant::now(),
                ));
            }
            Err(msg) => {
                self.status_notice = None;
                self.error_message = Some(msg);
            }
        }
        cx.notify();
    }
}

pub(crate) fn active_notice_if_fresh(
    notice: Option<&(String, Instant)>,
    now: Instant,
) -> Option<&str> {
    let (msg, created_at) = notice?;
    (now.saturating_duration_since(*created_at) < TASK_NOTICE_TTL).then_some(msg.as_str())
}

impl Render for TasksView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render_tasks_view(self, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_notice_expires_after_ttl() {
        let now = Instant::now();
        let fresh = (String::from("Pasted"), now);
        assert_eq!(active_notice_if_fresh(Some(&fresh), now), Some("Pasted"));
        assert_eq!(
            active_notice_if_fresh(Some(&fresh), now + Duration::from_secs(3)),
            Some("Pasted")
        );
        assert_eq!(
            active_notice_if_fresh(Some(&fresh), now + TASK_NOTICE_TTL),
            None
        );
    }
}
