use std::collections::HashMap;
use std::sync::Arc;

use ct_core::config_types::SavedContextState;
use ct_core::context::{ThreadId, WorkspaceId};
use ct_core::shared_runtime::SharedStateRuntime;
use ct_core::views::agents::{AgentCliPreset, list_agent_presets};
use ct_core::views::agents_monitor::{
    AgentPaneSnapshot, AgentStatus, PaneSurface, send_local_desktop_notification,
};
use gpui::{Context, Entity, Window, prelude::*};

use crate::nav::NavTabId;
use crate::theme::ThemeTokens;
use crate::views::agents_render::render_agents_view;
use crate::views::context_sessions_state::AutoCleanDaysCallback;
use crate::views::context_view::{
    ContextPanelView, ContextStateDirtyCallback, PaneBadgeCallback, PullSelectionCallback,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentsMode {
    Monitor,
    SharedContext,
}

pub type JumpToPaneCallback =
    Arc<dyn Fn(PaneSurface, String, Option<String>, &mut Window, &mut gpui::App) + Send + Sync>;
pub type LaunchAgentCallback =
    Arc<dyn Fn(AgentCliPreset, &mut Window, &mut gpui::App) + Send + Sync>;
pub type RefreshAgentsCallback = Arc<dyn Fn(&mut gpui::App) + Send + Sync>;

pub struct AgentsView {
    pub(crate) mode: AgentsMode,
    pub(crate) context_panel: Entity<ContextPanelView>,
    pub(crate) catalog: Vec<AgentCliPreset>,
    pub(crate) panes: Vec<AgentPaneSnapshot>,
    pub(crate) show_details: bool,
    pub(crate) notify_enabled: bool,
    pub(crate) last_alert: Option<String>,
    prev_states: HashMap<String, AgentStatus>,
    next_cursor: usize,
    pub(crate) theme: ThemeTokens,
    pub(crate) on_jump: JumpToPaneCallback,
    pub(crate) on_launch: LaunchAgentCallback,
    pub(crate) on_refresh: RefreshAgentsCallback,
}

impl AgentsView {
    #[allow(
        clippy::too_many_arguments,
        reason = "wires monitor and shared-context callbacks from CtTerminalApp"
    )]
    pub fn new(
        workspace_name: String,
        workspace_root: String,
        saved_context: Option<SavedContextState>,
        auto_clean_days: u32,
        shared_runtime: Arc<SharedStateRuntime>,
        theme: ThemeTokens,
        on_jump: JumpToPaneCallback,
        on_launch: LaunchAgentCallback,
        on_refresh: RefreshAgentsCallback,
        on_pull_selection: PullSelectionCallback,
        on_context_changed: ContextStateDirtyCallback,
        on_pane_badge: PaneBadgeCallback,
        on_auto_clean_days_changed: AutoCleanDaysCallback,
        cx: &mut Context<Self>,
    ) -> Self {
        let panel_theme = theme.clone();
        let context_panel = cx.new(|cx| {
            ContextPanelView::new(
                workspace_name,
                workspace_root,
                saved_context,
                auto_clean_days,
                shared_runtime,
                panel_theme,
                on_pull_selection,
                on_context_changed,
                on_pane_badge,
                on_auto_clean_days_changed,
                cx,
            )
        });
        let view = Self {
            mode: AgentsMode::Monitor,
            context_panel,
            catalog: Vec::new(),
            panes: Vec::new(),
            show_details: false,
            notify_enabled: true,
            last_alert: None,
            prev_states: HashMap::new(),
            next_cursor: 0,
            theme,
            on_jump,
            on_launch,
            on_refresh,
        };
        view.refresh_catalog_async(cx);
        view
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        self.context_panel
            .update(cx, |panel, cx| panel.set_theme(theme, cx));
        cx.notify();
    }

    pub fn sync_workspace(
        &mut self,
        workspace_name: String,
        workspace_root: String,
        saved: Option<SavedContextState>,
        cx: &mut Context<Self>,
    ) {
        self.context_panel.update(cx, |panel, cx| {
            panel.sync_workspace(workspace_name, workspace_root, saved, cx);
        });
        cx.notify();
    }

    pub fn export_context_state(&self, cx: &gpui::App) -> SavedContextState {
        self.context_panel.read(cx).saved_state()
    }

    pub fn active_runtime_workspace(
        &self,
        cx: &gpui::App,
    ) -> Option<(WorkspaceId, std::path::PathBuf)> {
        self.context_panel.read(cx).active_runtime_workspace()
    }

    pub fn active_delivery_budget(
        &self,
        cx: &gpui::App,
    ) -> ct_core::shared_runtime::TokenBudgetPreset {
        self.context_panel.read(cx).runtime_state.budget_preset
    }

    pub fn active_context_launch_target(
        &self,
        cx: &gpui::App,
    ) -> Option<(WorkspaceId, std::path::PathBuf, ThreadId, String)> {
        self.context_panel.read(cx).active_launch_target()
    }

    pub fn poll_context_sync_async(&mut self, cx: &mut Context<Self>) {
        self.context_panel
            .update(cx, |panel, cx| panel.poll_live_sync_async(cx));
    }

    pub fn run_periodic_context_clean_async(&mut self, cx: &mut Context<Self>) {
        self.context_panel
            .update(cx, |panel, cx| panel.clean_expired_sessions_async(true, cx));
    }

    pub fn refresh_catalog_async(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let presets = cx
                .background_executor()
                .spawn(async move { list_agent_presets() })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                v.catalog = presets;
                cx.notify();
            }) {
                tracing::debug!(error = %err, "agent catalog update dropped");
            }
        })
        .detach();
    }

    pub fn apply_poll_results(
        &mut self,
        next: Vec<AgentPaneSnapshot>,
        active_tab: NavTabId,
        cx: &mut Context<Self>,
    ) {
        let mut notifications: Vec<(String, String)> = Vec::new();
        for snap in &next {
            let prev = self.prev_states.get(&snap.pane_id).copied();
            let transitioned = snap.status.needs_attention() && prev != Some(snap.status);
            let is_hidden = match snap.surface {
                PaneSurface::Home => active_tab != NavTabId::Home,
                PaneSurface::Terminal => active_tab != NavTabId::Terminal,
            };
            if transitioned && is_hidden {
                let label = if snap.title.is_empty() {
                    snap.agent_label.clone()
                } else {
                    snap.title.clone()
                };
                let body = format!("{label} is {}", snap.status.label());
                self.last_alert = Some(body.clone());
                if self.notify_enabled {
                    notifications.push(("ct-terminal · Agent".to_string(), body));
                }
            }
        }
        self.prev_states = next.iter().map(|p| (p.pane_id.clone(), p.status)).collect();
        self.context_panel
            .update(cx, |panel, cx| panel.set_active_panes(next.clone(), cx));
        self.panes = next;

        if !notifications.is_empty() {
            cx.background_executor()
                .spawn(async move {
                    for (title, body) in notifications {
                        send_local_desktop_notification(&title, &body);
                    }
                })
                .detach();
        }
        cx.notify();
    }

    pub fn pick_next_waiting(&mut self) -> Option<(PaneSurface, String, Option<String>)> {
        let waiting: Vec<&AgentPaneSnapshot> = self
            .panes
            .iter()
            .filter(|p| p.status.needs_attention())
            .collect();
        if waiting.is_empty() {
            return None;
        }
        let idx = self.next_cursor % waiting.len();
        self.next_cursor = (idx + 1) % waiting.len();
        let target = waiting[idx];
        Some((
            target.surface,
            target.pane_id.clone(),
            target.group_id.clone(),
        ))
    }

    pub(crate) fn trigger_next_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((surface, pane_id, group_id)) = self.pick_next_waiting() {
            let cb = Arc::clone(&self.on_jump);
            cb(surface, pane_id, group_id, window, cx);
        }
    }
}

impl Render for AgentsView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render_agents_view(self, cx)
    }
}
