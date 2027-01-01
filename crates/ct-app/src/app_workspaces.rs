use ct_core::shared_runtime::SharedStateRuntime;
use std::sync::{Arc, Mutex};

use ct_core::config::{load_workspace_session, workspace_session_slug};
use ct_core::config_types::{AppConfig, SavedContextState, SessionState, WorkspaceProfileConfig};
use ct_core::layout::LayoutPreset;
use gpui::{Context, Entity, Window, prelude::*};

use crate::app::CtTerminalApp;
use crate::app_agents::{build_review_view, build_tasks_view, dirty_callback, font_delta_callback};
use crate::app_context::pane_closed_callback;
use crate::app_context_restore::prepare_restored_panes_for_runtime;
use crate::app_lifecycle::{CachedRecoveryDecision, decide_cached_recovery};
use crate::home_view::HomeView;
use crate::nav::{ActivePopover, NavTabId};
use crate::theme::{MAX_TERM_FONT_SIZE, MIN_TERM_FONT_SIZE, ThemeTokens};
use crate::theme_presets::find_theme_preset;
use crate::views::{
    files_view::FilesView, git_view::GitView, review_view::ReviewView, tasks_view::TasksView,
    terminal_view::TerminalView,
};

pub struct WorkspaceRuntime {
    pub profile_name: String,
    pub workspace_root: String,
    pub theme_id: String,
    pub font_size: u16,
    pub home_view: Entity<HomeView>,
    pub terminal_view: Entity<TerminalView>,
    pub files_view: Entity<FilesView>,
    pub git_view: Entity<GitView>,
    pub tasks_view: Entity<TasksView>,
    pub review_view: Entity<ReviewView>,
    pub shared_context: Option<SavedContextState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WorkspaceSwitchDecision {
    AlreadyActive,
    RestoreCached(String, String),
    LoadFresh(String),
}

pub(crate) fn plan_workspace_switch(
    cur: (&str, &str),
    target: (&str, &str),
    has_cached: impl FnOnce(&str) -> bool,
) -> WorkspaceSwitchDecision {
    let (out_k, in_k) = (
        workspace_session_slug(cur.0, cur.1),
        workspace_session_slug(target.0, target.1),
    );
    if out_k == in_k {
        WorkspaceSwitchDecision::AlreadyActive
    } else if has_cached(&in_k) {
        WorkspaceSwitchDecision::RestoreCached(out_k, in_k)
    } else {
        WorkspaceSwitchDecision::LoadFresh(out_k)
    }
}

pub(crate) fn build_workspace_runtime(
    config: &AppConfig,
    mut session: SessionState,
    session_dirty: &Arc<Mutex<bool>>,
    pending_font_delta: &Arc<Mutex<i8>>,
    shared_runtime: &Arc<SharedStateRuntime>,
    cx: &mut Context<CtTerminalApp>,
) -> (WorkspaceRuntime, ThemeTokens) {
    let spec = find_theme_preset(session.theme.as_deref().unwrap_or(&config.theme));
    let (theme_id, theme) = (spec.id.to_string(), ThemeTokens::from_preset(spec));
    let font_size = session
        .font_size
        .unwrap_or(config.font_size)
        .clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE);
    prepare_restored_panes_for_runtime(&mut session, shared_runtime);
    let (profile_name, workspace_root) = (session.active_workspace, session.workspace_root);
    let shared_ctx = session.shared_context;
    let preset = LayoutPreset::parse(&session.layout_preset);
    let pane_closed_cb = pane_closed_callback(workspace_root.clone(), Arc::clone(shared_runtime));
    let home_view = cx.new(|cx| {
        let mut h = HomeView::new(
            session.panes,
            preset,
            session.main_split_ratio,
            Some(session.focused_pane_id),
            font_size,
            workspace_root.clone(),
            config.shortcuts.clone(),
            theme.clone(),
            dirty_callback(session_dirty),
            font_delta_callback(pending_font_delta),
            cx,
        );
        h.set_on_pane_closed(pane_closed_cb);
        h
    });
    let terminal_view = cx.new(|cx| {
        TerminalView::new(
            session.terminal,
            font_size,
            workspace_root.clone(),
            config.shortcuts.clone(),
            theme.clone(),
            dirty_callback(session_dirty),
            font_delta_callback(pending_font_delta),
            cx,
        )
    });
    let (files_view, git_view) = (
        cx.new(|cx| FilesView::new(workspace_root.clone(), theme.clone(), cx)),
        cx.new(|cx| GitView::new(workspace_root.clone(), theme.clone(), cx)),
    );
    let tasks_view = build_tasks_view(workspace_root.clone(), theme.clone(), cx);
    let review_view = build_review_view(
        profile_name.clone(),
        workspace_root.clone(),
        config.workspaces.clone(),
        session.review,
        theme.clone(),
        Arc::clone(session_dirty),
        cx,
    );
    (
        WorkspaceRuntime {
            profile_name,
            workspace_root,
            theme_id,
            font_size,
            home_view,
            terminal_view,
            files_view,
            git_view,
            tasks_view,
            review_view,
            shared_context: shared_ctx,
        },
        theme,
    )
}

impl CtTerminalApp {
    pub fn switch_workspace(
        &mut self,
        workspace: WorkspaceProfileConfig,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_popover = ActivePopover::None;
        let decision = plan_workspace_switch(
            (&self.profile_name, &self.workspace_root),
            (&workspace.name, &workspace.root_path),
            |key| self.cached_workspaces.contains_key(key),
        );
        self.transient_notice = None;
        let (outgoing_key, incoming) = match decision {
            WorkspaceSwitchDecision::AlreadyActive => {
                cx.notify();
                return;
            }
            WorkspaceSwitchDecision::RestoreCached(outgoing_key, incoming_key) => {
                self.save_session_now(cx);
                let Some(cached) = self.cached_workspaces.remove(&incoming_key) else {
                    cx.notify();
                    return;
                };
                let in_recovery = self.session_recovery_workspaces.contains(&incoming_key);
                let repaired = if in_recovery {
                    load_workspace_session(&self.config, &workspace).ok()
                } else {
                    None
                };
                let cached_busy = cached.home_view.read(cx).busy_pane_count(cx)
                    + cached.terminal_view.read(cx).busy_pane_count(cx);
                let runtime = match (
                    decide_cached_recovery(in_recovery, repaired.is_some(), cached_busy),
                    repaired,
                ) {
                    (CachedRecoveryDecision::ReloadRepairedFromDisk, Some(repaired_session)) => {
                        cached.home_view.update(cx, |h, cx| h.terminate_all(cx));
                        cached.terminal_view.update(cx, |t, cx| t.terminate_all(cx));
                        self.session_recovery_workspaces.remove(&incoming_key);
                        self.transient_notice = Some((
                            format!("Restored repaired session for '{}'.", workspace.name),
                            std::time::Instant::now() + std::time::Duration::from_secs(6),
                        ));
                        build_workspace_runtime(
                            &self.config,
                            repaired_session,
                            &self.session_dirty,
                            &self.pending_font_delta,
                            &self.shared_runtime,
                            cx,
                        )
                        .0
                    }
                    (CachedRecoveryDecision::KeepCachedProtected, repaired_opt) => {
                        if repaired_opt.is_some() {
                            self.transient_notice = Some((
                                format!(
                                    "Repaired session detected for '{}'; autosave stays paused while processes run.",
                                    workspace.name
                                ),
                                std::time::Instant::now() + std::time::Duration::from_secs(6),
                            ));
                        }
                        self.refresh_cached_workspace_config(&cached, cx);
                        cached
                    }
                    _ => {
                        self.refresh_cached_workspace_config(&cached, cx);
                        cached
                    }
                };
                (outgoing_key, runtime)
            }
            WorkspaceSwitchDecision::LoadFresh(outgoing_key) => {
                self.save_session_now(cx);
                let incoming_slug = workspace_session_slug(&workspace.name, &workspace.root_path);
                let target = match load_workspace_session(&self.config, &workspace) {
                    Ok(sess) => {
                        self.session_recovery_workspaces.remove(&incoming_slug);
                        sess
                    }
                    Err(err) => {
                        tracing::error!(
                            workspace = %workspace.name,
                            error = %err,
                            "failed to load workspace session; entering recovery mode"
                        );
                        self.session_recovery_workspaces.insert(incoming_slug);
                        self.transient_notice = Some((
                            format!(
                                "Session recovery for '{}' (autosave paused): {err}",
                                workspace.name
                            ),
                            std::time::Instant::now() + std::time::Duration::from_secs(6),
                        ));
                        SessionState::for_workspace(&self.config, &workspace)
                    }
                };
                let (fresh, _) = build_workspace_runtime(
                    &self.config,
                    target,
                    &self.session_dirty,
                    &self.pending_font_delta,
                    &self.shared_runtime,
                    cx,
                );
                (outgoing_key, fresh)
            }
        };
        // Snapshot live context state synchronously before swapping workspaces.
        self.shared_context_state = Some(self.agents_view.read(cx).export_context_state(cx));
        let outgoing = self.swap_active_workspace(incoming);
        self.cached_workspaces.insert(outgoing_key, outgoing);
        self.sync_shared_views_theme(cx);
        self.agents_view.update(cx, |v, cx| {
            v.sync_workspace(
                self.profile_name.clone(),
                self.workspace_root.clone(),
                self.shared_context_state.clone(),
                cx,
            );
        });
        let focus = match self.active_tab {
            NavTabId::Home => self.home_view.read(cx).active_focus_handle(cx),
            NavTabId::Terminal => self.terminal_view.read(cx).active_focus_handle(cx),
            _ => None,
        };
        if let Some(h) = focus {
            h.focus(window, cx);
        }
        self.save_session_now(cx);
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_switch_skips_reload_for_same_and_cached_workspaces() {
        let slug = workspace_session_slug("A", "/a");
        assert_eq!(
            plan_workspace_switch(("A", "/a"), ("A", "/a"), |_| false),
            WorkspaceSwitchDecision::AlreadyActive
        );
        assert!(matches!(
            plan_workspace_switch(("A", "/a"), ("B", "/b"), |_| false),
            WorkspaceSwitchDecision::LoadFresh(_)
        ));
        assert!(matches!(
            plan_workspace_switch(("B", "/b"), ("A", "/a"), |k| k == slug),
            WorkspaceSwitchDecision::RestoreCached(_, _)
        ));
    }
}
