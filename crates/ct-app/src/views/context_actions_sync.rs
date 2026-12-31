use std::path::PathBuf;
use std::sync::Arc;

use ct_core::context::SearchInput;
use ct_core::shared_runtime::{
    NativeSyncStatus, ProjectionConfig, generate_shared_context_projections,
    sync_workspace_native_sessions_report,
};
use gpui::Context;

use crate::views::context_state::{parse_provider_filter, should_trigger_live_refresh};
use crate::views::context_view::{ContextPanelView, ContextSubPanel, ContextTogglePhase};

impl ContextPanelView {
    pub fn load_more_entries_async(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        // Consume cursor immediately so double-clicks cannot duplicate the next page.
        let Some(cursor) = self.next_cursor.take() else {
            return;
        };
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let seq = self.refresh_seq;
        let kind_filter = self.kind_filter;
        let (provider_filter, provider_unknown_only) =
            parse_provider_filter(self.provider_filter.as_deref());
        let query = self.applied_search_query.clone();
        let actor = self.human_actor();
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 2048, move |store| {
                        store.search(
                            &actor,
                            &tid,
                            SearchInput {
                                kind: kind_filter,
                                provider: provider_filter,
                                provider_unknown_only,
                                query: (!query.is_empty()).then_some(query),
                                limit: Some(20),
                                cursor: Some(cursor),
                                ..SearchInput::default()
                            },
                        )
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch || v.refresh_seq != seq {
                    return;
                }
                match res {
                    Ok(out) => {
                        v.entries.extend(out.items);
                        v.next_cursor = out.next;
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "load more dropped");
            }
        })
        .detach();
        cx.notify();
    }

    pub fn poll_live_sync_async(&mut self, cx: &mut Context<Self>) {
        if !self.is_enabled
            || self.toggle_phase != ContextTogglePhase::Enabled
            || self.is_loading
            || self.is_sync_in_flight
        {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        self.is_sync_in_flight = true;
        let last_rev = self.current_revision;
        let last_epoch = self.current_store_epoch.clone();
        let ws_root = PathBuf::from(self.workspace_root.clone());
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let sync_out = host.run_on_workspace(&ws_id, &path, 256, move |store| {
                        let now_ms = store.now_ms();
                        let sync_res =
                            sync_workspace_native_sessions_report(store, &ws_root, now_ms)
                                .map_err(|e| e.to_string());
                        let ws = store.workspace_state()?;
                        Ok((ws.store_epoch, ws.current_revision, sync_res, now_ms))
                    });
                    let (pairs, conns, open) = if host.is_workspace_mcp_enabled(&ws_id) {
                        (
                            host.list_pending_pairs(),
                            host.list_connections(Some(&ws_id)),
                            host.is_pairing_window_open(),
                        )
                    } else {
                        (Vec::new(), Vec::new(), false)
                    };
                    (sync_out, pairs, conns, open)
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                v.is_sync_in_flight = false;
                if !v.is_enabled {
                    return;
                }
                let (sync_opt, pairs, conns, open) = res;
                let changed = v.pending_pairs != pairs
                    || v.live_connections != conns
                    || v.pairing_window_open != open;
                v.pending_pairs = pairs;
                v.live_connections = conns;
                v.pairing_window_open = open;
                let (synced_count, db_changed) = match sync_opt {
                    Ok((ep, r, sync_res, now_ms)) => {
                        let count = match sync_res {
                            Ok(rep) => {
                                let st = rep.status();
                                v.runtime_state.last_sync_status = Some(st);
                                match st {
                                    NativeSyncStatus::Synced | NativeSyncStatus::Idle => {
                                        v.runtime_state.last_sync_ms = Some(now_ms);
                                        v.runtime_state.last_sync_error = None;
                                    }
                                    NativeSyncStatus::Unavailable => {
                                        v.runtime_state.last_sync_error = None;
                                    }
                                    NativeSyncStatus::Failed => {
                                        v.runtime_state.last_sync_error =
                                            rep.last_error.or_else(|| {
                                                Some(format!(
                                                    "{} session(s) failed sync",
                                                    rep.failed_sessions
                                                ))
                                            });
                                    }
                                }
                                v.runtime_state.last_synced_count = rep.inserted_messages;
                                rep.inserted_messages
                            }
                            Err(err_msg) => {
                                v.runtime_state.last_sync_status = Some(NativeSyncStatus::Failed);
                                v.runtime_state.last_sync_error = Some(err_msg);
                                0
                            }
                        };
                        (
                            count,
                            should_trigger_live_refresh(last_epoch.as_ref(), last_rev, &ep, r),
                        )
                    }
                    Err(err) => {
                        v.runtime_state.last_sync_status = Some(NativeSyncStatus::Failed);
                        v.runtime_state.last_sync_error = Some(err.to_string());
                        (0, false)
                    }
                };
                if db_changed {
                    v.refresh_workspace_async(cx);
                } else if changed {
                    v.reconcile_selected_handoff_target();
                    cx.notify();
                }
                if synced_count > 0
                    && matches!(
                        v.sub_panel,
                        ContextSubPanel::Conversations
                            | ContextSubPanel::Inspector
                            | ContextSubPanel::SyncHealth
                    )
                {
                    v.refresh_runtime_panel_async(cx);
                }
            }) {
                tracing::debug!(error = %err, "live sync callback dropped");
            }
        })
        .detach();
    }

    pub fn set_selected_thread_default(&mut self, cx: &mut Context<Self>) {
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let title = self
            .selected_thread_title()
            .unwrap_or_else(|| tid.as_str().into());
        self.default_thread_id = Some(tid);
        self.notify_saved_state(cx);
        self.status_notice = Some(format!("Set default thread to '{title}'."));
        cx.notify();
    }

    pub fn rename_selected_thread_from_input(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let title = self.new_thread_input.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.error_notice = Some("Type the new title in the thread box first.".into());
            cx.notify();
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let (epoch, host) = (self.workspace_epoch, Arc::clone(&self.shared_runtime));
        self.new_thread_input.update(cx, |f, cx| f.clear(cx));
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 512, move |s| {
                        s.rename_thread(&tid, &title)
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
                        v.status_notice = Some(format!("Renamed thread to '{}'", thr.title));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "rename thread callback dropped");
            }
        })
        .detach();
    }

    pub fn generate_projections_async(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let root = PathBuf::from(self.workspace_root.clone());
        let (epoch, host) = (self.workspace_epoch, Arc::clone(&self.shared_runtime));
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let cfg = ProjectionConfig::for_workspace_root(&root);
                    host.run_on_workspace(&ws_id, &path, 1024, move |s| {
                        generate_shared_context_projections(s, &cfg)
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(r) => {
                        v.status_notice = Some(format!(
                            "Generated .ct-context/: {} written, {} unchanged, {} cleaned (rev {}).",
                            r.files_written, r.files_skipped_unchanged, r.files_removed, r.workspace_revision
                        ));
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "projection callback dropped");
            }
        })
        .detach();
    }
}
