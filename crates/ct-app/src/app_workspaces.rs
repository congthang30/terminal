use std::mem;
use std::sync::{Arc, Mutex};

use ct_core::config::{
    load_workspace_session, save_workspace_session_only, workspace_session_slug,
};
use ct_core::config_types::{AppConfig, SessionState, WorkspaceProfileConfig};
use ct_core::layout::LayoutPreset;
use gpui::{Context, Entity, Window, prelude::*};

use crate::app::CtTerminalApp;
use crate::app_agents::{build_review_view, build_tasks_view, dirty_callback, font_delta_callback};
use crate::app_shortcuts::build_session_state;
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WorkspaceSwitchDecision {
    AlreadyActive,
    RestoreCached(String, String),
    LoadFresh(String),
}

pub(crate) fn plan_workspace_switch(
    current_name: &str,
    current_root: &str,
    target_name: &str,
    target_root: &str,
    has_cached: impl FnOnce(&str) -> bool,
) -> WorkspaceSwitchDecision {
    let outgoing_key = workspace_session_slug(current_name, current_root);
    let incoming_key = workspace_session_slug(target_name, target_root);
    if outgoing_key == incoming_key {
        WorkspaceSwitchDecision::AlreadyActive
    } else if has_cached(&incoming_key) {
        WorkspaceSwitchDecision::RestoreCached(outgoing_key, incoming_key)
    } else {
        WorkspaceSwitchDecision::LoadFresh(outgoing_key)
    }
}

pub(crate) fn build_workspace_runtime(
    config: &AppConfig,
    session: SessionState,
    session_dirty: &Arc<Mutex<bool>>,
    pending_font_delta: &Arc<Mutex<i8>>,
    cx: &mut Context<CtTerminalApp>,
) -> (WorkspaceRuntime, ThemeTokens) {
    let spec = find_theme_preset(session.theme.as_deref().unwrap_or(&config.theme));
    let (theme_id, theme) = (spec.id.to_string(), ThemeTokens::from_preset(spec));
    let font_size = session
        .font_size
        .unwrap_or(config.font_size)
        .clamp(MIN_TERM_FONT_SIZE, MAX_TERM_FONT_SIZE);
    let (profile_name, workspace_root) = (session.active_workspace, session.workspace_root);
    let (preset, split_ratio, focused) = (
        LayoutPreset::parse(&session.layout_preset),
        session.main_split_ratio,
        session.focused_pane_id,
    );
    let home_view = cx.new(|cx| {
        HomeView::new(
            session.panes,
            preset,
            split_ratio,
            Some(focused),
            font_size,
            workspace_root.clone(),
            config.shortcuts.clone(),
            theme.clone(),
            dirty_callback(session_dirty),
            font_delta_callback(pending_font_delta),
            cx,
        )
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
    let files_view = cx.new(|cx| FilesView::new(workspace_root.clone(), theme.clone(), cx));
    let git_view = cx.new(|cx| GitView::new(workspace_root.clone(), theme.clone(), cx));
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
    let runtime = WorkspaceRuntime {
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
    };
    (runtime, theme)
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
            &self.profile_name,
            &self.workspace_root,
            &workspace.name,
            &workspace.root_path,
            |key| self.cached_workspaces.contains_key(key),
        );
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
                let (sc, ws_list) = (
                    self.config.shortcuts.clone(),
                    self.config.workspaces.clone(),
                );
                cached
                    .home_view
                    .update(cx, |h, cx| h.set_shortcuts(sc.clone(), cx));
                cached
                    .terminal_view
                    .update(cx, |t, cx| t.set_shortcuts(sc, cx));
                cached
                    .review_view
                    .update(cx, |r, cx| r.set_workspaces(ws_list, cx));
                (outgoing_key, cached)
            }
            WorkspaceSwitchDecision::LoadFresh(outgoing_key) => {
                self.save_session_now(cx);
                let target = load_workspace_session(&self.config, &workspace)
                    .unwrap_or_else(|_| SessionState::for_workspace(&self.config, &workspace));
                let (fresh, _) = build_workspace_runtime(
                    &self.config,
                    target,
                    &self.session_dirty,
                    &self.pending_font_delta,
                    cx,
                );
                (outgoing_key, fresh)
            }
        };
        let outgoing = self.swap_active_workspace(incoming);
        self.cached_workspaces.insert(outgoing_key, outgoing);
        self.sync_shared_views_theme(cx);
        let focus = match self.active_tab {
            NavTabId::Home => self.home_view.read(cx).active_focus_handle(cx),
            NavTabId::Terminal => self.terminal_view.read(cx).active_focus_handle(cx),
            _ => None,
        };
        if let Some(handle) = focus {
            handle.focus(window, cx);
        }
        self.save_session_now(cx);
        cx.notify();
    }

    fn swap_active_workspace(&mut self, incoming: WorkspaceRuntime) -> WorkspaceRuntime {
        WorkspaceRuntime {
            profile_name: mem::replace(&mut self.profile_name, incoming.profile_name),
            workspace_root: mem::replace(&mut self.workspace_root, incoming.workspace_root),
            theme_id: mem::replace(&mut self.theme_id, incoming.theme_id),
            font_size: mem::replace(&mut self.font_size, incoming.font_size),
            home_view: mem::replace(&mut self.home_view, incoming.home_view),
            terminal_view: mem::replace(&mut self.terminal_view, incoming.terminal_view),
            files_view: mem::replace(&mut self.files_view, incoming.files_view),
            git_view: mem::replace(&mut self.git_view, incoming.git_view),
            tasks_view: mem::replace(&mut self.tasks_view, incoming.tasks_view),
            review_view: mem::replace(&mut self.review_view, incoming.review_view),
        }
    }

    fn sync_shared_views_theme(&mut self, cx: &mut Context<Self>) {
        let preset = find_theme_preset(&self.theme_id);
        let next = ThemeTokens::from_preset(preset);
        self.theme_id = preset.id.to_string();
        self.theme = next.clone();
        self.config.theme = self.theme_id.clone();
        self.docker_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.ports_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.agents_view
            .update(cx, |v, cx| v.set_theme(next.clone(), cx));
        self.menu_view
            .update(cx, |v, cx| v.set_theme(self.theme_id.clone(), next, cx));
    }

    pub(crate) fn cached_busy_panes(&self, cx: &gpui::App) -> usize {
        self.cached_workspaces
            .values()
            .map(|ws| {
                ws.home_view.read(cx).busy_pane_count(cx)
                    + ws.terminal_view.read(cx).busy_pane_count(cx)
            })
            .sum()
    }

    pub(crate) fn save_all_sessions_now(&self, cx: &gpui::App) {
        for ws in self.cached_workspaces.values() {
            let session = build_session_state(
                &ws.profile_name,
                &ws.workspace_root,
                ws.font_size,
                &ws.theme_id,
                &ws.home_view,
                &ws.terminal_view,
                &ws.review_view,
                cx,
            );
            if let Err(err) = save_workspace_session_only(&session) {
                tracing::warn!(error = %err, "failed to save cached workspace session");
            }
        }
        // WHY: save active workspace last so session.toml points to it on next launch.
        self.save_session_now(cx);
    }

    pub(crate) fn terminate_cached_workspaces(&mut self, cx: &mut Context<Self>) {
        for ws in self.cached_workspaces.values() {
            ws.home_view.update(cx, |home, cx| home.terminate_all(cx));
            ws.terminal_view
                .update(cx, |term, cx| term.terminate_all(cx));
        }
        self.cached_workspaces.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_switch_skips_reload_for_same_and_cached_workspaces() {
        assert_eq!(
            plan_workspace_switch("Miniapps", "/mn", "Miniapps", "/mn", |_| false),
            WorkspaceSwitchDecision::AlreadyActive
        );
        assert!(matches!(
            plan_workspace_switch("Miniapps", "/mn", "Clawzy", "/cz", |_| false),
            WorkspaceSwitchDecision::LoadFresh(_)
        ));
        assert!(matches!(
            plan_workspace_switch("Clawzy", "/cz", "Miniapps", "/mn", |k| {
                k == workspace_session_slug("Miniapps", "/mn")
            }),
            WorkspaceSwitchDecision::RestoreCached(_, _)
        ));
    }
}
