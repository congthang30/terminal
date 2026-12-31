use std::sync::Arc;

use ct_core::config_types::SavedPaneThreadPin;
use ct_core::context::{EntryRef, GrantId, ProviderId};
use gpui::Context;

use crate::views::context_view::ContextPanelView;

impl ContextPanelView {
    pub fn toggle_pairing_window(&mut self, cx: &mut Context<Self>) {
        if self.context_host.is_pairing_window_open() {
            self.context_host.close_pairing_window();
            self.pending_pairs = self.context_host.list_pending_pairs();
            self.status_notice = Some("Manual pairing window closed.".into());
        } else {
            match self.context_host.open_pairing_window() {
                Ok(_) => {
                    self.status_notice = Some(
                        "Pairing window open (120s). Ask your CLI to call context_pair_info."
                            .into(),
                    );
                }
                Err(err) => self.error_notice = Some(err.to_string()),
            }
        }
        cx.notify();
    }

    pub fn approve_pending_pair_async(
        &mut self,
        pair_id: String,
        single_doc: Option<EntryRef>,
        label: String,
        cx: &mut Context<Self>,
    ) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread before approving connection.".into());
            cx.notify();
            return;
        };
        let gen_id = self.generation;
        let host = Arc::clone(&self.context_host);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.approve_pending_pair(&ws_id, &path, &tid, &pair_id, single_doc, label)
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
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
        if self.context_host.reject_pending_pair(&pair_id) {
            self.pending_pairs = self.context_host.list_pending_pairs();
            self.status_notice = Some("Rejected pending pairing request.".into());
        }
        cx.notify();
    }

    pub fn authorize_managed_pane_async(
        &mut self,
        pane_id: String,
        shell_pid: u32,
        agent_label: String,
        cx: &mut Context<Self>,
    ) {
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
        let gen_id = self.generation;
        let host = Arc::clone(&self.context_host);
        let pid_c = pane_id.clone();
        let tid_str = tid.as_str().to_string();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.register_managed_pane(
                        pid_c,
                        shell_pid,
                        prov,
                        is_isolated,
                        Some((&ws_id, &path, &tid, agent_label)),
                    )
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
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
                        cb(pane_id, Some(thread_title.clone()), cx);
                        v.status_notice = Some(format!(
                            "Authorized pane (PID {shell_pid}) for '{thread_title}'."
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
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let gen_id = self.generation;
        let host = Arc::clone(&self.context_host);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.revoke_grant(&ws_id, &path, &grant_id)
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(_) => {
                        v.status_notice = Some("Grant revoked in SQLite & live registry.".into());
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
