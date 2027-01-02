use std::sync::Arc;

use ct_core::context::{
    ContextClock, ContextSessionId, ContextSessionRecord, WorkspaceRegistry,
    WorkspaceSessionCatalog, storage_bytes_for_session,
};
use gpui::Context;

use crate::views::context_sessions_state::ContextSessionUiRow;
use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

impl ContextPanelView {
    pub fn set_auto_clean_days(&mut self, days: u32, cx: &mut Context<Self>) {
        self.sessions_state.auto_clean_days = days;
        (Arc::clone(&self.on_auto_clean_days_changed))(days, cx);
        self.status_notice = Some(if days == 0 {
            "Auto-clean disabled (0 days).".into()
        } else {
            format!("Auto-clean threshold set to {days} day(s) of inactivity.")
        });
        cx.notify();
    }

    pub fn refresh_context_sessions_async(&mut self, cx: &mut Context<Self>) {
        if !self.is_enabled {
            return;
        }
        let (name, root, epoch) = (
            self.workspace_name.clone(),
            self.workspace_root.clone(),
            self.workspace_epoch,
        );
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
                    let ws = reg
                        .register_or_resolve(&name, &root, ContextClock::System.now_ms())
                        .map_err(|e| e.to_string())?;
                    let ws_dir = reg.workspace_dir(&ws.id);
                    let cat =
                        WorkspaceSessionCatalog::open(&ws_dir, ws.id.clone(), ContextClock::System)
                            .map_err(|e| e.to_string())?;
                    let sessions = cat.list_sessions().map_err(|e| e.to_string())?;
                    let in_use = host
                        .in_use_session_counts(&ws_dir, &ws.id, ContextClock::System)
                        .unwrap_or_default();
                    let rows = sessions
                        .into_iter()
                        .map(|record| ContextSessionUiRow {
                            storage_bytes: storage_bytes_for_session(&record),
                            in_use_count: in_use.get(&record.session_id).copied().unwrap_or(0),
                            record,
                        })
                        .collect();
                    Ok::<Vec<ContextSessionUiRow>, String>(rows)
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(rows) => {
                        if let Some(sel) = rows.iter().find(|r| r.record.is_selected) {
                            v.sessions_state.selected_session_id =
                                Some(sel.record.session_id.clone());
                        }
                        v.sessions_state.rows = rows;
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "context sessions refresh dropped");
            }
        })
        .detach();
    }

    pub fn create_context_session_async(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let raw_name = self.new_session_input.read(cx).value().trim().to_string();
        let session_name = if raw_name.is_empty() {
            format!("Session {}", self.sessions_state.rows.len() + 1)
        } else {
            raw_name
        };
        self.new_session_input.update(cx, |f, cx| f.clear(cx));
        let (name, root, epoch) = (
            self.workspace_name.clone(),
            self.workspace_root.clone(),
            self.workspace_epoch,
        );
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let now_ms = ContextClock::System.now_ms();
                    let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
                    let ws = reg
                        .register_or_resolve(&name, &root, now_ms)
                        .map_err(|e| e.to_string())?;
                    let mut cat = WorkspaceSessionCatalog::open(
                        &reg.workspace_dir(&ws.id),
                        ws.id,
                        ContextClock::System,
                    )
                    .map_err(|e| e.to_string())?;
                    cat.create_session(&session_name, now_ms)
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(rec) => v.select_context_session_async(rec.session_id, cx),
                    Err(msg) => {
                        v.error_notice = Some(msg);
                        cx.notify();
                    }
                }
            }) {
                tracing::debug!(error = %err, "create context session dropped");
            }
        })
        .detach();
    }

    pub fn select_context_session_async(
        &mut self,
        session_id: ContextSessionId,
        cx: &mut Context<Self>,
    ) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        self.workspace_epoch = self.workspace_epoch.wrapping_add(1);
        self.refresh_seq = self.refresh_seq.wrapping_add(1);
        self.runtime_state.invalidate_async_views();
        self.sessions_state.pending_delete_id = None;
        let (epoch, name, root) = (
            self.workspace_epoch,
            self.workspace_name.clone(),
            self.workspace_root.clone(),
        );
        let host = Arc::clone(&self.shared_runtime);
        let has_running_panes = !self.active_panes.is_empty();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let now_ms = ContextClock::System.now_ms();
                    let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
                    let ws = reg
                        .register_or_resolve(&name, &root, now_ms)
                        .map_err(|e| e.to_string())?;
                    let Some(rec) = host
                        .select_workspace_session_ordered(
                            &reg.workspace_dir(&ws.id),
                            &ws.id,
                            &session_id,
                            epoch,
                            ContextClock::System,
                        )
                        .map_err(|e| e.to_string())?
                    else {
                        return Ok::<Option<(ContextSessionRecord, i64)>, String>(None);
                    };
                    let rev = host
                        .enable_workspace(&ws.id, &rec.db_path)
                        .map_err(|e| e.to_string())?;
                    Ok(Some((rec, rev)))
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(None) => return,
                    Ok(Some((rec, rev))) => {
                        v.sessions_state.selected_session_id = Some(rec.session_id.clone());
                        v.db_path = Some(rec.db_path.clone());
                        v.current_revision = rev;
                        v.error_notice = None;
                        v.status_notice = Some(if has_running_panes {
                            format!(
                                "Selected session '{}'. New agents will use it; running tabs keep their current session.",
                                rec.name
                            )
                        } else {
                            format!("Selected context session '{}'.", rec.name)
                        });
                        v.refresh_workspace_async(cx);
                        v.refresh_runtime_panel_async(cx);
                        v.refresh_context_sessions_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "select context session dropped");
            }
        })
        .detach();
        cx.notify();
    }

    pub fn rename_selected_context_session_async(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.sessions_state.selected_session_id.clone() else {
            return;
        };
        let new_name = self.new_session_input.read(cx).value().trim().to_string();
        if new_name.is_empty() {
            self.error_notice = Some("Type a new name in the session box first.".into());
            cx.notify();
            return;
        }
        self.new_session_input.update(cx, |f, cx| f.clear(cx));
        self.run_catalog_mutation(cx, move |cat| {
            let rec = cat.rename_session(&sid, &new_name)?;
            Ok(format!("Renamed session to '{}'.", rec.name))
        });
    }

    pub fn toggle_pin_context_session_async(
        &mut self,
        session_id: ContextSessionId,
        is_pinned: bool,
        cx: &mut Context<Self>,
    ) {
        self.run_catalog_mutation(cx, move |cat| {
            let rec = cat.set_session_pinned(&session_id, is_pinned)?;
            Ok(format!(
                "{} session '{}'.",
                if is_pinned { "Pinned" } else { "Unpinned" },
                rec.name
            ))
        });
    }

    fn run_catalog_mutation<F>(&mut self, cx: &mut Context<Self>, f: F)
    where
        F: FnOnce(&mut WorkspaceSessionCatalog) -> Result<String, ct_core::context::ContextError>
            + Send
            + 'static,
    {
        let (name, root, epoch) = (
            self.workspace_name.clone(),
            self.workspace_root.clone(),
            self.workspace_epoch,
        );
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
                    let ws = reg
                        .register_or_resolve(&name, &root, ContextClock::System.now_ms())
                        .map_err(|e| e.to_string())?;
                    let mut cat = WorkspaceSessionCatalog::open(
                        &reg.workspace_dir(&ws.id),
                        ws.id,
                        ContextClock::System,
                    )
                    .map_err(|e| e.to_string())?;
                    f(&mut cat).map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(notice) => {
                        v.status_notice = Some(notice);
                        v.refresh_context_sessions_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "catalog mutation dropped");
            }
        })
        .detach();
    }
}
