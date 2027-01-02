use ct_core::shared_runtime::SharedStateRuntime;
use std::sync::{Arc, Mutex, atomic::AtomicU64};

use ct_core::config::{
    load_workspace_session, read_existing_workspace_session, workspace_session_slug,
};
use ct_core::config_types::{AppConfig, SavedContextState, SessionState, WorkspaceProfileConfig};
use ct_core::layout::LayoutPreset;
use gpui::{Context, Entity, Window, prelude::*};

use crate::app::CtTerminalApp;
use crate::app_agents::{build_review_view, build_tasks_view, dirty_callback, font_delta_callback};
use crate::app_context::pane_closed_callback;
use crate::app_context_restore::prepare_restored_panes_for_runtime;
use crate::home_view::HomeView;
use crate::nav::ActivePopover;
use crate::session_retry::{AutosaveRetryTracker, CachedRecoveryDecision, decide_cached_recovery};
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
    pub session_dirty: Arc<AtomicU64>,
    pub session_save_retry: AutosaveRetryTracker,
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
    pending_font_delta: &Arc<Mutex<i8>>,
    shared_runtime: &Arc<SharedStateRuntime>,
    cx: &mut Context<CtTerminalApp>,
) -> (WorkspaceRuntime, ThemeTokens) {
    let session_dirty = Arc::new(AtomicU64::new(0));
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
            dirty_callback(&session_dirty),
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
            dirty_callback(&session_dirty),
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
        Arc::clone(&session_dirty),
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
            session_dirty,
            session_save_retry: AutosaveRetryTracker::default(),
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
                self.save_active_session_async(cx);
                let Some(cached) = self.cached_workspaces.remove(&incoming_key) else {
                    cx.notify();
                    return;
                };
                let in_recovery = self.session_recovery_workspaces.contains(&incoming_key);
                let repaired = in_recovery
                    .then(|| read_existing_workspace_session(&workspace).ok().flatten())
                    .flatten();
                let cached_live_panes = cached.home_view.read(cx).live_pane_count()
                    + cached.terminal_view.read(cx).live_pane_count();
                let runtime = match (
                    decide_cached_recovery(in_recovery, repaired.is_some(), cached_live_panes),
                    repaired,
                ) {
                    (CachedRecoveryDecision::ReloadRepairedFromDisk, Some(repaired_session)) => {
                        self.session_recovery_workspaces.remove(&incoming_key);
                        self.transient_notice = Some((
                            format!("Restored repaired session for '{}'.", workspace.name),
                            std::time::Instant::now() + std::time::Duration::from_secs(6),
                        ));
                        build_workspace_runtime(
                            &self.config,
                            repaired_session,
                            &self.pending_font_delta,
                            &self.shared_runtime,
                            cx,
                        )
                        .0
                    }
                    (CachedRecoveryDecision::KeepCachedProtected, repaired_opt) => {
                        if repaired_opt.is_some() {
                            let msg = format!(
                                "Repaired session found for '{}'; keeping live terminals in recovery (autosave paused). Unload workspace to load it.",
                                workspace.name
                            );
                            let ttl = std::time::Instant::now() + std::time::Duration::from_secs(6);
                            self.transient_notice = Some((msg, ttl));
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
                self.save_active_session_async(cx);
                let incoming_slug = workspace_session_slug(&workspace.name, &workspace.root_path);
                let pending_unload = self.pending_unloads.remove(&incoming_slug);
                let target = if let Some(pending) = &pending_unload {
                    self.session_recovery_workspaces.remove(&incoming_slug);
                    pending.session.clone()
                } else {
                    match load_workspace_session(&self.config, &workspace) {
                        Ok(sess) => {
                            self.session_recovery_workspaces.remove(&incoming_slug);
                            sess
                        }
                        Err(err) => {
                            tracing::error!(ws = %workspace.name, error = %err, "load session failed");
                            self.session_recovery_workspaces.insert(incoming_slug);
                            let msg = format!(
                                "Session recovery for '{}' (autosave paused): {err}",
                                workspace.name
                            );
                            self.transient_notice = Some((
                                msg,
                                std::time::Instant::now() + std::time::Duration::from_secs(6),
                            ));
                            SessionState::for_workspace(&self.config, &workspace)
                        }
                    }
                };
                let (mut fresh, _) = build_workspace_runtime(
                    &self.config,
                    target,
                    &self.pending_font_delta,
                    &self.shared_runtime,
                    cx,
                );
                if let Some(pending) = pending_unload {
                    fresh.session_save_retry = pending.retry;
                    fresh.session_save_retry.in_flight_gen = None;
                    fresh.session_save_retry.pending_retry = true;
                }
                (outgoing_key, fresh)
            }
        };
        // Snapshot live context state synchronously before swapping workspaces.
        self.shared_context_state = Some(self.agents_view.read(cx).export_context_state(cx));
        let outgoing = self.swap_active_workspace(incoming);
        self.cached_workspaces.insert(outgoing_key, outgoing);
        self.sync_shared_views_theme(cx);
        self.agents_view.update(cx, |v, cx| {
            let (name, root, ctx) = (
                self.profile_name.clone(),
                self.workspace_root.clone(),
                self.shared_context_state.clone(),
            );
            v.sync_workspace(name, root, ctx, cx);
        });
        self.restore_active_tab_focus(window, cx);
        self.save_active_session_async(cx);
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
