use std::path::PathBuf;
use std::sync::Arc;

use ct_core::context::{ProviderId, SearchInput, ThreadId, WorkspaceId};
use gpui::Context;

use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

impl ContextPanelView {
    pub(crate) fn clear_all_workspace_drafts_and_state(&mut self, cx: &mut Context<Self>) {
        for field in [
            &self.new_thread_input,
            &self.search_input,
            &self.share_title_input,
            &self.share_body_input,
            &self.inbox_target_input,
            &self.inbox_desc_input,
            &self.claim_path_input,
        ] {
            field.update(cx, |f, cx| f.clear(cx));
        }
        self.workspace_id = None;
        self.db_path = None;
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
        self.active_panes.clear();
        self.error_notice = None;
        self.status_notice = None;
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
        let seq = self.refresh_seq;
        let kind_filter = self.kind_filter;
        let provider_filter = self
            .provider_filter
            .as_deref()
            .and_then(|p| ProviderId::parse(p).ok());
        let query = self.applied_search_query.clone();
        let actor = self.human_actor();
        let host = Arc::clone(&self.context_host);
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
                if v.workspace_epoch != epoch || v.refresh_seq != seq {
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
        let host = Arc::clone(&self.context_host);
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
        let host = Arc::clone(&self.context_host);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 512, move |store| {
                        if is_archived {
                            store.restore_thread(&tid)
                        } else {
                            store.archive_thread(&tid)
                        }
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
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.context_host);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let rev = host
                        .run_on_workspace(&ws_id, &path, 128, |store| {
                            Ok(store.workspace_state()?.current_revision)
                        })
                        .ok();
                    let pairs = host.list_pending_pairs();
                    let conns = host.list_connections(Some(&ws_id));
                    let open = host.is_pairing_window_open();
                    (rev, pairs, conns, open)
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
                let (rev_opt, pairs, conns, open) = res;
                let changed = v.pending_pairs != pairs
                    || v.live_connections != conns
                    || v.pairing_window_open != open;
                v.pending_pairs = pairs;
                v.live_connections = conns;
                v.pairing_window_open = open;
                if rev_opt.is_some_and(|r| r > last_rev) {
                    v.refresh_workspace_async(cx);
                } else if changed {
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "live sync callback dropped");
            }
        })
        .detach();
    }
}
