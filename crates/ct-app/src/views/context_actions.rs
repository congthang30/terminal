use std::path::PathBuf;
use std::sync::Arc;

use ct_core::context::{
    Actor, AgentTask, AutoPublishProviderPolicy, EntryMeta, EntryRef, FileClaim, GrantBinding,
    LiveConnectionRecord, PendingPairSummary, SearchInput, StoreEpoch, ThreadId, ThreadRecord,
    WorkspaceId, WorkspaceSnapshotRequest,
};
use gpui::Context;

use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

pub(crate) struct WorkspaceContextSnapshot {
    pub workspace_id: WorkspaceId,
    pub db_path: PathBuf,
    pub store_epoch: StoreEpoch,
    pub revision: i64,
    pub threads: Vec<ThreadRecord>,
    pub selected_thread: Option<ThreadId>,
    pub entries: Vec<EntryMeta>,
    pub next_cursor: Option<String>,
    pub applied_query: String,
    pub grants: Vec<GrantBinding>,
    pub pending_pairs: Vec<PendingPairSummary>,
    pub live_connections: Vec<LiveConnectionRecord>,
    pub pairing_window_open: bool,
    pub claims: Vec<FileClaim>,
    pub auto_publish_policies: Vec<AutoPublishProviderPolicy>,
    pub tasks: Vec<AgentTask>,
}

impl ContextPanelView {
    pub(crate) fn human_actor(&self) -> Actor {
        Actor::human("User")
    }

    pub(crate) fn select_entry_ref(&mut self, entry_ref: EntryRef, cx: &mut Context<Self>) {
        self.load_entry_preview_async(entry_ref, cx);
    }

    pub fn toggle_enabled(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.toggle_phase,
            ContextTogglePhase::Enabling | ContextTogglePhase::Disabling
        ) {
            return;
        }
        if self.is_enabled {
            self.disable_workspace_async(cx);
        } else {
            // Keep is_enabled = false until SQLite enable & IPC startup succeed.
            self.toggle_phase = ContextTogglePhase::Enabling;
            self.error_notice = None;
            self.status_notice = Some("Enabling Shared Context & starting local IPC...".into());
            self.enable_and_load_workspace_async(cx);
            cx.notify();
        }
    }

    pub(crate) fn enable_and_load_workspace_async(&mut self, cx: &mut Context<Self>) {
        self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        let epoch = self.workspace_epoch;
        let name = self.workspace_name.clone();
        let root = self.workspace_root.clone();
        let want_mcp = self.runtime_state.mcp_enabled;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let (ws_id, db_path) = Self::resolve_workspace_db(&name, &root)?;
                    let rev = host
                        .enable_workspace(&ws_id, &db_path)
                        .map_err(|e| e.to_string())?;
                    if want_mcp
                        && let Err(err) =
                            host.set_workspace_mcp_enabled(&ws_id, Some(&db_path), true)
                    {
                        tracing::debug!(error = %err, "workspace mcp enable skipped");
                    }
                    Ok::<(WorkspaceId, PathBuf, i64), String>((ws_id, db_path, rev))
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok((ws_id, db_path, rev)) => {
                        v.workspace_id = Some(ws_id);
                        v.db_path = Some(db_path);
                        v.current_revision = rev;
                        v.is_enabled = true;
                        v.toggle_phase = ContextTogglePhase::Enabled;
                        v.status_notice = None;
                        v.notify_saved_state(cx);
                        v.refresh_workspace_async(cx);
                        v.refresh_runtime_panel_async(cx);
                        v.refresh_context_sessions_async(cx);
                        v.clean_expired_sessions_async(true, cx);
                    }
                    Err(msg) => {
                        v.is_enabled = false;
                        v.toggle_phase = ContextTogglePhase::Failed;
                        v.error_notice = Some(format!("Enable failed: {msg}"));
                    }
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "enable callback dropped");
            }
        })
        .detach();
    }

    fn disable_workspace_async(&mut self, cx: &mut Context<Self>) {
        self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        self.toggle_phase = ContextTogglePhase::Disabling;
        self.error_notice = None;
        self.status_notice = Some("Disabling Shared Context & revoking grants in SQLite...".into());
        let epoch = self.workspace_epoch;
        let name = self.workspace_name.clone();
        let root = self.workspace_root.clone();
        let host = Arc::clone(&self.shared_runtime);
        let panes_to_clear: Vec<String> = self
            .pane_pins
            .iter()
            .map(|p| p.pane_id.clone())
            .chain(self.active_panes.iter().map(|p| p.pane_id.clone()))
            .collect();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let (ws_id, db_path) = Self::resolve_workspace_db(&name, &root)?;
                    host.disable_workspace(&ws_id, &db_path)
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(rev) => {
                        v.is_enabled = false;
                        v.toggle_phase = ContextTogglePhase::Disabled;
                        v.clear_all_workspace_drafts_and_state(cx);
                        v.pane_pins.clear();
                        let badge_cb = Arc::clone(&v.on_pane_badge);
                        let (ws_n, ws_r) = (v.workspace_name.clone(), v.workspace_root.clone());
                        for pid in panes_to_clear {
                            badge_cb(ws_n.clone(), ws_r.clone(), pid, None, cx);
                        }
                        v.status_notice = Some(format!(
                            "Shared Context disabled & all active grants revoked (rev {rev})."
                        ));
                        v.notify_saved_state(cx);
                    }
                    Err(msg) => {
                        v.toggle_phase = ContextTogglePhase::Failed;
                        v.error_notice = Some(format!("Disable/revoke failed: {msg}"));
                    }
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "disable callback dropped");
            }
        })
        .detach();
        cx.notify();
    }

    pub fn refresh_workspace_async(&mut self, cx: &mut Context<Self>) {
        if !self.is_enabled || self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        self.refresh_seq = self.refresh_seq.wrapping_add(1);
        self.is_loading = true;
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let seq = self.refresh_seq;
        let name = self.workspace_name.clone();
        let root = self.workspace_root.clone();
        let show_archived = self.show_archived;
        let preferred = self.selected_thread_id.clone();
        let kind_filter = self.kind_filter;
        let (provider_filter, provider_unknown_only) =
            crate::views::context_state::parse_provider_filter(self.provider_filter.as_deref());
        let query = self.search_input.read(cx).value().trim().to_string();
        let actor = self.human_actor();
        let host = Arc::clone(&self.shared_runtime);

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let (ws_id, db_path) = Self::resolve_workspace_db(&name, &root)?;
                    let host_c = Arc::clone(&host);
                    let ws_c = ws_id.clone();
                    let db_c = db_path.clone();
                    let q_applied = query.clone();
                    host.run_on_workspace(&ws_id, &db_path, 4096, move |store| {
                        let snap = store.read_workspace_snapshot(
                            &actor,
                            WorkspaceSnapshotRequest {
                                include_archived: show_archived,
                                preferred_thread: preferred,
                                search_input: SearchInput {
                                    kind: kind_filter,
                                    provider: provider_filter,
                                    provider_unknown_only,
                                    query: (!query.is_empty()).then_some(query),
                                    limit: Some(20),
                                    ..SearchInput::default()
                                },
                            },
                        )?;
                        let mcp_on = host_c.is_workspace_mcp_enabled(&ws_c);
                        Ok(WorkspaceContextSnapshot {
                            workspace_id: ws_c.clone(),
                            db_path: db_c,
                            store_epoch: snap.store_epoch,
                            revision: snap.current_revision,
                            threads: snap.threads,
                            selected_thread: snap.selected_thread,
                            entries: snap.entries,
                            next_cursor: snap.next_cursor,
                            applied_query: q_applied,
                            grants: snap.grants,
                            pending_pairs: if mcp_on {
                                host_c.list_pending_pairs()
                            } else {
                                Vec::new()
                            },
                            live_connections: if mcp_on {
                                host_c.list_connections(Some(&ws_c))
                            } else {
                                Vec::new()
                            },
                            pairing_window_open: mcp_on && host_c.is_pairing_window_open(),
                            claims: snap.claims,
                            auto_publish_policies: snap.auto_publish_policies,
                            tasks: snap.tasks,
                        })
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch || v.refresh_seq != seq {
                    return;
                }
                v.is_loading = false;
                match res {
                    Ok(snap) => {
                        v.workspace_id = Some(snap.workspace_id);
                        v.db_path = Some(snap.db_path);
                        v.current_store_epoch = Some(snap.store_epoch);
                        v.current_revision = snap.revision;
                        v.threads = snap.threads;
                        v.selected_thread_id = snap.selected_thread;
                        v.entries = snap.entries;
                        v.next_cursor = snap.next_cursor;
                        v.applied_search_query = snap.applied_query;
                        v.grants = snap.grants;
                        v.pending_pairs = snap.pending_pairs;
                        v.live_connections = snap.live_connections;
                        v.pairing_window_open = snap.pairing_window_open;
                        v.claims = snap.claims;
                        v.auto_publish_policies = snap.auto_publish_policies;
                        v.tasks = snap.tasks;
                        v.reconcile_selected_handoff_target();
                        v.error_notice = None;
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "context refresh dropped");
            }
        })
        .detach();
    }
}
