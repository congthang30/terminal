use std::sync::Arc;

use ct_core::context::AcquireClaimInput;
use gpui::{ClipboardItem, Context};

use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

impl ContextPanelView {
    pub fn acquire_claim_from_input(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread before adding an advisory claim.".into());
            cx.notify();
            return;
        };
        let rel_path = self.claim_path_input.read(cx).value().trim().to_string();
        if rel_path.is_empty() {
            return;
        }
        let actor = self.human_actor();
        // Match ct-context-mcp default worktree_key (`workspace_id`) so UI & MCP conflicts align.
        let wt_key = ws_id.as_str().to_string();
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 512, move |store| {
                        store.acquire_file_claim_as(
                            &actor,
                            AcquireClaimInput {
                                thread_id: tid,
                                worktree_key: wt_key,
                                rel_path,
                                owner_principal: "user".into(),
                                task_id: None,
                                ttl_ms: 15 * 60 * 1000,
                            },
                        )
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch {
                    return;
                }
                match res {
                    Ok(Ok(claim)) => {
                        v.claim_path_input.update(cx, |f, cx| f.clear(cx));
                        v.status_notice = Some(format!(
                            "Advisory claim set on '{}' (not an OS lock).",
                            claim.display_path
                        ));
                        v.refresh_workspace_async(cx);
                    }
                    Ok(Err(conflict)) => {
                        v.error_notice = Some(format!(
                            "Conflict: '{}' already claimed by {}",
                            conflict.requested_path, conflict.conflicting_owner
                        ));
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "claim callback dropped");
            }
        })
        .detach();
    }

    pub fn release_claim_async(&mut self, claim_id: String, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let actor = self.human_actor();
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 256, move |store| {
                        store.release_file_claim_as(&actor, &tid, &claim_id)
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch {
                    return;
                }
                match res {
                    Ok(_) => {
                        v.status_notice = Some("Released advisory file claim.".into());
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "release claim dropped");
            }
        })
        .detach();
    }

    pub fn copy_provider_setup_cmd(&mut self, cmd: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(cmd));
        self.status_notice = Some("Copied provider MCP setup command to clipboard.".into());
        cx.notify();
    }

    pub fn set_auto_publish_kill_switch_async(
        &mut self,
        provider_id: Option<String>,
        active: bool,
        cx: &mut Context<Self>,
    ) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        let scope_label = provider_id
            .clone()
            .unwrap_or_else(|| "all providers".into());
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 256, move |store| {
                        store.set_auto_publish_kill_switch(provider_id.as_deref(), active)
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(rev) => {
                        let verb = if active { "activated" } else { "cleared" };
                        v.status_notice = Some(format!(
                            "Auto-Publish kill switch {verb} for {scope_label} (rev {rev})."
                        ));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "kill switch callback dropped");
            }
        })
        .detach();
    }

    pub fn revoke_auto_publish_policy_async(
        &mut self,
        provider_id: String,
        cx: &mut Context<Self>,
    ) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        let prov_label = provider_id.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 256, move |store| {
                        store.revoke_auto_publish_policy(&provider_id)
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(_) => {
                        v.status_notice = Some(format!(
                            "Disabled & revoked Auto-Publish consent for {prov_label}."
                        ));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "revoke auto publish callback dropped");
            }
        })
        .detach();
    }
}
