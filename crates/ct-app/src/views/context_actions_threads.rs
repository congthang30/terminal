use std::path::PathBuf;
use std::sync::Arc;

use ct_core::config_types::SavedContextState;
use ct_core::context::{
    ContextClock, ThreadId, WorkspaceId, WorkspaceRegistry, WorkspaceSessionCatalog,
};
use gpui::Context;

use crate::views::context_state::extract_local_pane_id;
use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

impl ContextPanelView {
    pub fn saved_state(&self) -> SavedContextState {
        SavedContextState {
            is_enabled: self.is_enabled,
            mcp_enabled: self.runtime_state.mcp_enabled,
            delivery_budget: Some(self.runtime_state.budget_preset.to_label()),
            default_thread_id: self
                .default_thread_id
                .as_ref()
                .map(|t| t.as_str().to_string()),
            pane_pins: self.pane_pins.clone(),
        }
    }

    pub(crate) fn notify_saved_state(&self, cx: &mut gpui::App) {
        let cb = Arc::clone(&self.on_state_changed);
        let (n, r, s) = (
            self.workspace_name.clone(),
            self.workspace_root.clone(),
            self.saved_state(),
        );
        cb(n, r, s, cx);
    }

    pub(crate) fn selected_thread_title(&self) -> Option<String> {
        let tid = self.selected_thread_id.as_ref()?;
        self.threads
            .iter()
            .find(|t| &t.id == tid)
            .map(|t| t.title.clone())
    }

    pub(crate) fn resolve_workspace_db(
        name: &str,
        root: &str,
    ) -> Result<(WorkspaceId, PathBuf), String> {
        let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
        let ws = reg
            .register_or_resolve(name, root, ContextClock::System.now_ms())
            .map_err(|e| e.to_string())?;
        let ws_dir = reg.workspace_dir(&ws.id);
        let cat = WorkspaceSessionCatalog::open(&ws_dir, ws.id.clone(), ContextClock::System)
            .map_err(|e| e.to_string())?;
        let selected = cat.get_selected_session().map_err(|e| e.to_string())?;
        Ok((ws.id, selected.db_path))
    }
    pub(crate) fn clear_all_workspace_drafts_and_state(&mut self, cx: &mut Context<Self>) {
        self.thread_epoch = self.thread_epoch.wrapping_add(1);
        self.preview_seq = self.preview_seq.wrapping_add(1);
        self.sessions_state.clear_workspace_rows();
        for field in [
            &self.new_session_input,
            &self.new_thread_input,
            &self.search_input,
            &self.share_title_input,
            &self.share_body_input,
            &self.inbox_desc_input,
            &self.inbox_expected_output_input,
            &self.claim_path_input,
        ] {
            field.update(cx, |f, cx| f.clear(cx));
        }
        self.workspace_id = None;
        self.db_path = None;
        self.current_store_epoch = None;
        self.current_revision = 0;
        self.is_loading = false;
        self.is_sync_in_flight = false;
        self.pairing_window_open = false;
        self.pair_provider_override = None;
        self.applied_search_query.clear();
        self.threads.clear();
        self.entries.clear();
        self.next_cursor = None;
        self.kind_filter = None;
        self.provider_filter = None;
        self.selected_entry = None;
        self.thread_summary_text = None;
        self.series_history.clear();
        self.pending_delete_id = None;
        self.grants.clear();
        self.pending_pairs.clear();
        self.live_connections.clear();
        self.claims.clear();
        self.auto_publish_policies.clear();
        self.tasks.clear();
        self.selected_handoff_target = None;
        self.active_panes.clear();
        self.error_notice = None;
        self.status_notice = None;
    }

    pub fn select_thread(&mut self, tid: ThreadId, cx: &mut Context<Self>) {
        if self.selected_thread_id.as_ref() == Some(&tid) {
            return;
        }
        self.thread_epoch = self.thread_epoch.wrapping_add(1);
        self.preview_seq = self.preview_seq.wrapping_add(1);
        self.selected_thread_id = Some(tid);
        self.entries.clear();
        self.next_cursor = None;
        self.selected_entry = None;
        self.thread_summary_text = None;
        self.series_history.clear();
        self.pending_delete_id = None;
        self.tasks.clear();
        self.claims.clear();
        self.selected_handoff_target = None;
        self.error_notice = None;
        for field in [
            &self.share_title_input,
            &self.share_body_input,
            &self.inbox_desc_input,
            &self.inbox_expected_output_input,
            &self.claim_path_input,
        ] {
            field.update(cx, |f, cx| f.clear(cx));
        }
        self.refresh_workspace_async(cx);
        cx.notify();
    }

    pub fn active_runtime_workspace(&self) -> Option<(WorkspaceId, PathBuf)> {
        if !self.is_enabled || self.toggle_phase != ContextTogglePhase::Enabled {
            return None;
        }
        Some((self.workspace_id.clone()?, self.db_path.clone()?))
    }

    pub fn active_launch_target(&self) -> Option<(WorkspaceId, PathBuf, ThreadId, String)> {
        if !self.is_enabled || self.toggle_phase != ContextTogglePhase::Enabled {
            return None;
        }
        let ws_id = self.workspace_id.clone()?;
        let db_path = self.db_path.clone()?;
        let tid = self
            .selected_thread_id
            .clone()
            .or_else(|| self.default_thread_id.clone())?;
        let title = self
            .threads
            .iter()
            .find(|t| t.id == tid)
            .map(|t| t.title.clone())
            .unwrap_or_else(|| tid.as_str().to_string());
        Some((ws_id, db_path, tid, title))
    }

    pub fn create_thread_from_input(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let title = self.new_thread_input.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.error_notice = Some("Enter a thread title first.".into());
            cx.notify();
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        self.new_thread_input.update(cx, |f, cx| f.clear(cx));
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 512, move |store| {
                        store.create_thread(&title)
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(thr) => {
                        v.selected_thread_id = Some(thr.id.clone());
                        if v.default_thread_id.is_none() {
                            v.default_thread_id = Some(thr.id);
                            v.notify_saved_state(cx);
                        }
                        v.status_notice = Some(format!("Created thread '{}'", thr.title));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "create thread callback dropped");
            }
        })
        .detach();
    }

    pub fn toggle_archive_selected_thread(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let is_archived = self
            .threads
            .iter()
            .find(|t| t.id == tid)
            .is_some_and(|t| t.archived);
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        let tid_c = tid.clone();
        let ws_c = ws_id.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let thr = host
                        .run_on_workspace(&ws_id, &path, 512, move |store| {
                            if is_archived {
                                store.restore_thread(&tid)
                            } else {
                                store.archive_thread(&tid)
                            }
                        })
                        .map_err(|e| e.to_string())?;
                    let affected = if thr.archived {
                        host.revoke_thread_connections(&ws_c, &tid_c)
                    } else {
                        Vec::new()
                    };
                    Ok::<_, String>((thr, affected))
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok((thr, affected)) => {
                        if thr.archived {
                            let mut panes_to_clear: Vec<String> = v
                                .pane_pins
                                .iter()
                                .filter(|p| p.thread_id == thr.id.as_str())
                                .map(|p| p.pane_id.clone())
                                .collect();
                            for key in affected {
                                if let Some(pid) = extract_local_pane_id(&v.workspace_root, &key)
                                    && !panes_to_clear.contains(&pid)
                                {
                                    panes_to_clear.push(pid);
                                }
                            }
                            v.pane_pins.retain(|p| p.thread_id != thr.id.as_str());
                            let cb = Arc::clone(&v.on_pane_badge);
                            let (ws_n, ws_r) = (v.workspace_name.clone(), v.workspace_root.clone());
                            for pid in panes_to_clear {
                                cb(ws_n.clone(), ws_r.clone(), pid, None, cx);
                            }
                            v.notify_saved_state(cx);
                        }
                        let verb = if thr.archived { "Archived" } else { "Restored" };
                        v.status_notice = Some(format!("{verb} thread '{}'", thr.title));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "archive thread callback dropped");
            }
        })
        .detach();
    }
}
