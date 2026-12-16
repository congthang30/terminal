use std::collections::HashMap;
use std::sync::Arc;

use ct_core::views::agents::{AgentCliPreset, list_agent_presets};
use ct_core::views::agents_monitor::{
    AgentPaneSnapshot, AgentStatus, PaneSurface, send_local_desktop_notification,
};
use gpui::{Context, Window, prelude::*};

use crate::nav::NavTabId;
use crate::theme::ThemeTokens;
use crate::views::agents_render::render_agents_view;

pub type JumpToPaneCallback =
    Arc<dyn Fn(PaneSurface, String, Option<String>, &mut Window, &mut gpui::App) + Send + Sync>;
pub type LaunchAgentCallback =
    Arc<dyn Fn(AgentCliPreset, &mut Window, &mut gpui::App) + Send + Sync>;
pub type RefreshAgentsCallback = Arc<dyn Fn(&mut gpui::App) + Send + Sync>;

pub struct AgentsView {
    pub(crate) catalog: Vec<AgentCliPreset>,
    pub(crate) panes: Vec<AgentPaneSnapshot>,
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
    pub fn new(
        theme: ThemeTokens,
        on_jump: JumpToPaneCallback,
        on_launch: LaunchAgentCallback,
        on_refresh: RefreshAgentsCallback,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = Self {
            catalog: Vec::new(),
            panes: Vec::new(),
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
        self.theme = theme;
        cx.notify();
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
