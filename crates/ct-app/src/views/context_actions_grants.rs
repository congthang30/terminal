use std::sync::Arc;

use ct_core::config_types::SavedPaneThreadPin;
use ct_core::context::{AuthorizationMode, GrantId, ProviderId};
use gpui::Context;

use crate::app_context::managed_pane_key;
use crate::views::context_state::{badge_phase_for_mode, extract_local_pane_id, format_pane_badge};
use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

impl ContextPanelView {
    pub fn toggle_pairing_window(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let close = self.pairing_window_open;
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    if close {
                        host.close_pairing_window();
                        Ok::<(bool, Vec<_>), String>((false, host.list_pending_pairs()))
                    } else {
                        host.open_pairing_window().map_err(|e| e.to_string())?;
                        Ok((true, host.list_pending_pairs()))
                    }
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok((opened, pairs)) => {
                        v.pairing_window_open = opened;
                        v.pending_pairs = pairs;
                        v.status_notice = Some(if opened {
                            "Pairing window open (120s). Ask your CLI to call context_pair_info."
                                .into()
                        } else {
                            "Manual pairing window closed.".into()
                        });
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "toggle pairing callback dropped");
            }
        })
        .detach();
    }

    pub fn approve_pending_pair_async(
        &mut self,
        pair_id: String,
        mode: AuthorizationMode,
        confirmed_provider: Option<ProviderId>,
        label: String,
        cx: &mut Context<Self>,
    ) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread before approving connection.".into());
            cx.notify();
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.approve_pending_pair_with_policy(
                        &ws_id,
                        &path,
                        &tid,
                        &pair_id,
                        mode,
                        confirmed_provider,
                        label,
                    )
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(conn) => {
                        v.status_notice = Some(format!(
                            "Bound live connection {} ({})",
                            conn.connection_id.as_str(),
                            conn.status.label()
                        ));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "approve pair callback dropped");
            }
        })
        .detach();
    }

    pub fn reject_pending_pair(&mut self, pair_id: String, cx: &mut Context<Self>) {
        if self.shared_runtime.reject_pending_pair(&pair_id) {
            self.pending_pairs = self.shared_runtime.list_pending_pairs();
            self.status_notice = Some("Rejected pending pairing request.".into());
        }
        cx.notify();
    }

    pub fn authorize_managed_pane_async(
        &mut self,
        pane_id: String,
        shell_pid: u32,
        agent_label: String,
        mode: AuthorizationMode,
        cx: &mut Context<Self>,
    ) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread first.".into());
            cx.notify();
            return;
        };
        if shell_pid == 0 {
            self.error_notice =
                Some("Pane process PID unavailable; use Manual Pairing window instead.".into());
            cx.notify();
            return;
        }
        let thread_title = self
            .selected_thread_title()
            .unwrap_or_else(|| tid.as_str().into());
        let lower = agent_label.to_ascii_lowercase();
        let prov = ["codex", "agy", "claude", "gemini"]
            .into_iter()
            .find(|p| lower.contains(p))
            .and_then(|p| ProviderId::parse(p).ok());
        let is_isolated =
            prov.as_ref().is_none_or(|p| p.as_str() != "agy") || lower.contains("no-server");
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        let pane_key = managed_pane_key(&self.workspace_root, &pane_id);
        let tid_str = tid.as_str().to_string();
        let mode_label = match &mode {
            AuthorizationMode::ReadOnly => "Read-Only",
            AuthorizationMode::ExplicitUserThreadWrite => "Read+Write",
            AuthorizationMode::ConversationBound(_) => "Conversation-Bound",
            AuthorizationMode::SingleDocument(_) => "1-Doc",
        };
        let badge_label = format_pane_badge(&thread_title, badge_phase_for_mode(&mode));
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.register_managed_pane_authorized(
                        pane_key,
                        shell_pid,
                        prov,
                        is_isolated,
                        Some((&ws_id, &path, &tid, agent_label)),
                        mode,
                        None,
                    )
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(_) => {
                        v.pane_pins.retain(|p| p.pane_id != pane_id);
                        v.pane_pins.push(SavedPaneThreadPin {
                            pane_id: pane_id.clone(),
                            thread_id: tid_str,
                        });
                        v.notify_saved_state(cx);
                        let cb = Arc::clone(&v.on_pane_badge);
                        cb(
                            v.workspace_name.clone(),
                            v.workspace_root.clone(),
                            pane_id,
                            Some(badge_label),
                            cx,
                        );
                        v.status_notice = Some(format!(
                            "Authorized pane (PID {shell_pid}, {mode_label}) for '{thread_title}'."
                        ));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "authorize pane callback dropped");
            }
        })
        .detach();
    }

    pub fn revoke_grant_by_id(&mut self, grant_id: GrantId, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.revoke_grant_with_panes(&ws_id, &path, &grant_id)
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok((_, pane_keys)) => {
                        let mut cleared_any = false;
                        let cb = Arc::clone(&v.on_pane_badge);
                        let (ws_n, ws_r) = (v.workspace_name.clone(), v.workspace_root.clone());
                        for key in pane_keys {
                            if let Some(local_id) = extract_local_pane_id(&ws_r, &key) {
                                let before = v.pane_pins.len();
                                v.pane_pins.retain(|p| p.pane_id != local_id);
                                if v.pane_pins.len() != before {
                                    cleared_any = true;
                                }
                                cb(ws_n.clone(), ws_r.clone(), local_id, None, cx);
                            }
                        }
                        if cleared_any {
                            v.notify_saved_state(cx);
                        }
                        v.status_notice =
                            Some("Grant revoked in SQLite, live registry, and pane badges.".into());
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "revoke callback dropped");
            }
        })
        .detach();
    }
}
