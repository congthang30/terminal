use std::sync::{Arc, Mutex};

use ct_core::config_types::{SavedReviewState, WorkspaceProfileConfig};
use ct_core::context::SharedContextHost;
use ct_core::pty::PaneId;
use ct_core::views::agents_monitor::{PaneProbeInput, PaneSurface, inspect_agent_panes};
use gpui::{Context, Entity, Window, prelude::*};

use crate::app::CtTerminalApp;
use crate::nav::NavTabId;
use crate::theme::ThemeTokens;
use crate::views::agents_view::AgentsView;
use crate::views::review_view::ReviewView;
use crate::views::tasks_view::TasksView;

pub(crate) fn dirty_callback(
    session_dirty: &Arc<Mutex<bool>>,
) -> Option<Arc<dyn Fn() + Send + Sync>> {
    let flag = Arc::clone(session_dirty);
    Some(Arc::new(move || {
        if let Ok(mut g) = flag.lock() {
            *g = true;
        }
    }))
}

pub(crate) fn font_delta_callback(
    pending_delta: &Arc<Mutex<i8>>,
) -> Option<Arc<dyn Fn(i8) + Send + Sync>> {
    let slot = Arc::clone(pending_delta);
    Some(Arc::new(move |d| {
        if let Ok(mut g) = slot.lock() {
            *g = g.saturating_add(d);
        }
    }))
}

pub(crate) fn build_tasks_view(
    workspace_root: String,
    theme: ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> Entity<TasksView> {
    let weak = cx.weak_entity();
    cx.new(|cx| {
        TasksView::new(
            workspace_root,
            theme,
            Arc::new(move |text, window, cx| {
                if let Err(err) = weak.update(cx, |app, cx| {
                    app.send_text_to_focused_pane(&text, window, cx);
                }) {
                    tracing::debug!(error = %err, "send task to pane dropped");
                }
            }),
            cx,
        )
    })
}

pub(crate) fn build_review_view(
    profile_name: String,
    workspace_root: String,
    workspaces: Vec<WorkspaceProfileConfig>,
    initial_marks: Option<SavedReviewState>,
    theme: ThemeTokens,
    session_dirty: Arc<Mutex<bool>>,
    cx: &mut Context<CtTerminalApp>,
) -> Entity<ReviewView> {
    cx.new(|cx| {
        ReviewView::new(
            profile_name,
            workspace_root,
            workspaces,
            initial_marks,
            theme,
            Some(Arc::new(move || {
                if let Ok(mut g) = session_dirty.lock() {
                    *g = true;
                }
            })),
            cx,
        )
    })
}

pub(crate) fn build_agents_view(
    workspace_name: String,
    workspace_root: String,
    saved_context: Option<ct_core::config_types::SavedContextState>,
    context_host: Arc<SharedContextHost>,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> Entity<AgentsView> {
    let weak_jump = cx.weak_entity();
    let weak_launch = cx.weak_entity();
    let weak_refresh = cx.weak_entity();
    let weak_sel = cx.weak_entity();
    let weak_ctx = cx.weak_entity();
    let weak_badge = cx.weak_entity();
    let t = theme.clone();
    cx.new(|cx| {
        AgentsView::new(
            workspace_name,
            workspace_root,
            saved_context,
            context_host,
            t,
            Arc::new(move |surface, pane_id, group_id, window, cx| {
                let weak = weak_jump.clone();
                if let Err(err) = weak.update(cx, |app, cx| {
                    app.jump_to_agent_pane(surface, &pane_id, group_id.as_deref(), window, cx);
                }) {
                    tracing::debug!(error = %err, "agent jump dropped");
                }
            }),
            Arc::new(move |preset, window, cx| {
                let weak = weak_launch.clone();
                if let Err(err) = weak.update(cx, |app, cx| {
                    app.launch_agent_pane(&preset, window, cx);
                }) {
                    tracing::debug!(error = %err, "agent launch dropped");
                }
            }),
            Arc::new(move |cx| {
                let weak = weak_refresh.clone();
                cx.defer(move |cx| {
                    if let Err(err) = weak.update(cx, |app, cx| app.poll_agents_now(cx)) {
                        tracing::debug!(error = %err, "agent refresh dropped");
                    }
                });
            }),
            Arc::new(move |cx| {
                weak_sel
                    .upgrade()
                    .and_then(|app| app.read(cx).home_view.read(cx).focused_selected_text(cx))
            }),
            Arc::new(move |saved, cx| {
                let weak = weak_ctx.clone();
                cx.defer(move |cx| {
                    if let Err(err) = weak.update(cx, |app, _| {
                        app.shared_context_state = Some(saved);
                        app.mark_session_dirty();
                    }) {
                        tracing::debug!(error = %err, "context state dirty dropped");
                    }
                });
            }),
            Arc::new(move |pane_id, label, cx| {
                let weak = weak_badge.clone();
                cx.defer(move |cx| {
                    if let Err(err) = weak.update(cx, |app, cx| {
                        app.home_view
                            .update(cx, |h, cx| h.set_pane_thread_badge(&pane_id, label, cx));
                    }) {
                        tracing::debug!(error = %err, "pane badge update dropped");
                    }
                });
            }),
            cx,
        )
    })
}

impl CtTerminalApp {
    pub(crate) fn collect_pane_probes(&self, cx: &gpui::App) -> Vec<PaneProbeInput> {
        let mut out = Vec::new();
        let ws = self.profile_name.clone();
        let home = self.home_view.read(cx);
        for rec in &home.panes {
            let term = rec.terminal.read(cx);
            let rt = term.runtime_info();
            let cwd = term.current_cwd().unwrap_or_else(|| rec.cwd.clone());
            out.push(PaneProbeInput {
                pane_id: rec.id.as_str().to_string(),
                group_id: None,
                surface: PaneSurface::Home,
                workspace_name: ws.clone(),
                title: rec.title.clone(),
                cwd,
                startup_cmd: rec.startup_cmd.clone(),
                shell_pid: rt.shell_pid,
                foreground_pgid: rt.foreground_pgid,
                has_foreground_job: rt.has_foreground_job,
                is_exited: rt.is_exited,
                exit_code: rt.exit_code,
                has_spawn_error: rt.has_spawn_error,
                age_secs: rt.age_secs,
            });
        }
        let term_view = self.terminal_view.read(cx);
        for group in &term_view.groups {
            for tab in &group.tabs {
                let term = tab.terminal.read(cx);
                let rt = term.runtime_info();
                let cwd = term.current_cwd().unwrap_or_else(|| tab.cwd.clone());
                out.push(PaneProbeInput {
                    pane_id: tab.id.as_str().to_string(),
                    group_id: Some(group.id.clone()),
                    surface: PaneSurface::Terminal,
                    workspace_name: ws.clone(),
                    title: tab.title.clone(),
                    cwd,
                    startup_cmd: None,
                    shell_pid: rt.shell_pid,
                    foreground_pgid: rt.foreground_pgid,
                    has_foreground_job: rt.has_foreground_job,
                    is_exited: rt.is_exited,
                    exit_code: rt.exit_code,
                    has_spawn_error: rt.has_spawn_error,
                    age_secs: rt.age_secs,
                });
            }
        }
        out
    }

    pub(crate) fn poll_agents_now(&self, cx: &mut Context<Self>) {
        let probes = self.collect_pane_probes(cx);
        let active_tab = self.active_tab;
        let agents_entity = self.agents_view.clone();
        cx.spawn(async move |_, cx| {
            let results = cx
                .background_executor()
                .spawn(async move { inspect_agent_panes(probes) })
                .await;
            agents_entity.update(cx, |v, cx| {
                v.apply_poll_results(results, active_tab, cx);
            });
        })
        .detach();
    }

    pub(crate) fn poll_context_sync_now(&self, cx: &mut Context<Self>) {
        self.agents_view
            .update(cx, |v, cx| v.poll_context_sync_async(cx));
    }

    pub(crate) fn jump_to_agent_pane(
        &mut self,
        surface: PaneSurface,
        pane_id: &str,
        group_id: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(pid) = PaneId::parse(pane_id.to_string()) else {
            return;
        };
        match surface {
            PaneSurface::Home => {
                self.select_tab(NavTabId::Home, window, cx);
                self.home_view
                    .update(cx, |home, cx| home.focus_pane_by_id(&pid, window, cx));
            }
            PaneSurface::Terminal => {
                self.select_tab(NavTabId::Terminal, window, cx);
                if let Some(gid) = group_id {
                    self.terminal_view
                        .update(cx, |t, cx| t.select_tab(gid, &pid, window, cx));
                }
            }
        }
    }

    pub(crate) fn jump_to_next_waiting_agent(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self.agents_view.update(cx, |v, _| v.pick_next_waiting());
        if let Some((surface, pane_id, group_id)) = target {
            self.jump_to_agent_pane(surface, &pane_id, group_id.as_deref(), window, cx);
        } else {
            self.select_tab(NavTabId::Agents, window, cx);
        }
    }

    pub(crate) fn send_text_to_focused_pane(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target_term = {
            let home = self.home_view.read(cx);
            let focused = home.focused_pane_id.as_ref();
            home.panes
                .iter()
                .find(|p| focused == Some(&p.id))
                .or_else(|| home.panes.first())
                .map(|p| p.terminal.clone())
        };
        if let Some(term) = target_term {
            // Paste command into pane input without auto-pressing Enter so the user can review first.
            term.update(cx, |t, _| t.write_text_without_enter(text));
            self.select_tab(NavTabId::Home, window, cx);
        }
    }
}
