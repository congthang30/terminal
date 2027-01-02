use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};

use ct_core::{
    config_types::{SavedReviewState, WorkspaceProfileConfig},
    pty::PaneId,
    shared_runtime::SharedStateRuntime,
    views::agents_monitor::{PaneProbeInput, PaneSurface, inspect_agent_panes},
};
use gpui::{Context, Entity, Window, prelude::*};

use crate::{
    app::CtTerminalApp,
    nav::NavTabId,
    theme::ThemeTokens,
    views::{agents_view::AgentsView, review_view::ReviewView, tasks_view::TasksView},
    workspace_picker::PendingConfigAction,
};

pub(crate) fn dirty_callback(
    session_dirty: &Arc<AtomicU64>,
) -> Option<Arc<dyn Fn() + Send + Sync>> {
    let seq = Arc::clone(session_dirty);
    Some(Arc::new(move || {
        seq.fetch_add(1, Ordering::Relaxed);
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
                weak.update(cx, |app, cx| {
                    app.send_text_to_focused_pane(&text, window, cx)
                })
                .unwrap_or_else(|_| Err("Workspace window unavailable.".to_string()))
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
    session_dirty: Arc<AtomicU64>,
    cx: &mut Context<CtTerminalApp>,
) -> Entity<ReviewView> {
    cx.new(|cx| {
        ReviewView::new(
            profile_name,
            workspace_root,
            workspaces,
            initial_marks,
            theme,
            dirty_callback(&session_dirty),
            cx,
        )
    })
}

pub(crate) fn build_agents_view(
    workspace_name: String,
    workspace_root: String,
    saved_context: Option<ct_core::config_types::SavedContextState>,
    auto_clean_days: u32,
    shared_runtime: Arc<SharedStateRuntime>,
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> Entity<AgentsView> {
    let weak_app = cx.weak_entity();
    let (weak_jump, weak_launch, weak_refresh) =
        (weak_app.clone(), weak_app.clone(), weak_app.clone());
    let (weak_sel, weak_ctx, weak_badge, weak_clean) = (
        weak_app.clone(),
        weak_app.clone(),
        weak_app.clone(),
        weak_app,
    );
    let t = theme.clone();
    cx.new(|cx| {
        AgentsView::new(
            workspace_name,
            workspace_root,
            saved_context,
            auto_clean_days,
            shared_runtime,
            t,
            Arc::new(move |surface, pane_id, group_id, window, cx| {
                if let Err(err) = weak_jump.update(cx, |app, cx| {
                    app.jump_to_agent_pane(surface, &pane_id, group_id.as_deref(), window, cx);
                }) {
                    tracing::debug!(error = %err, "agent jump dropped");
                }
            }),
            Arc::new(move |preset, window, cx| {
                if let Err(err) = weak_launch.update(cx, |app, cx| {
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
            Arc::new(move |ws_name, ws_root, saved, cx| {
                let weak = weak_ctx.clone();
                cx.defer(move |cx| {
                    if let Err(err) = weak.update(cx, |app, _| {
                        if app.profile_name == ws_name && app.workspace_root == ws_root {
                            app.shared_context_state = Some(saved);
                            app.mark_session_dirty();
                        }
                    }) {
                        tracing::debug!(error = %err, "context state dirty dropped");
                    }
                });
            }),
            Arc::new(move |ws_name, ws_root, pane_id, label, cx| {
                let weak = weak_badge.clone();
                cx.defer(move |cx| {
                    if let Err(err) = weak.update(cx, |app, cx| {
                        if app.profile_name == ws_name && app.workspace_root == ws_root {
                            app.home_view
                                .update(cx, |h, cx| h.set_pane_thread_badge(&pane_id, label, cx));
                        }
                    }) {
                        tracing::debug!(error = %err, "pane badge update dropped");
                    }
                });
            }),
            Arc::new(move |days, cx| {
                let weak = weak_clean.clone();
                cx.defer(move |cx| {
                    if let Err(err) = weak.update(cx, |app, cx| {
                        let mut next = app.config.clone();
                        next.context_session_auto_clean_days = days;
                        app.request_save_config(next, PendingConfigAction::SaveSettings, None, cx);
                    }) {
                        tracing::debug!(error = %err, "auto-clean config save dropped");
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
        let ws_name = self.profile_name.clone();
        let ws_root = self.workspace_root.clone();
        let weak = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let results = cx
                .background_executor()
                .spawn(async move { inspect_agent_panes(probes) })
                .await;
            if let Err(err) = weak.update(cx, |app, cx| {
                if app.profile_name != ws_name || app.workspace_root != ws_root {
                    return;
                }
                app.agents_view.update(cx, |v, cx| {
                    v.apply_poll_results(results, active_tab, cx);
                });
            }) {
                tracing::debug!(error = %err, "poll agents callback dropped");
            }
        })
        .detach();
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
        if let Some((surface, pane_id, group_id)) =
            self.agents_view.update(cx, |v, _| v.pick_next_waiting())
        {
            self.jump_to_agent_pane(surface, &pane_id, group_id.as_deref(), window, cx);
        } else {
            self.select_tab(NavTabId::Agents, window, cx);
        }
    }
}
