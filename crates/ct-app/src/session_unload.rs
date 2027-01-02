use std::collections::HashSet;
use std::sync::atomic::Ordering;

use ct_core::config::workspace_session_slug;
use ct_core::config_types::WorkspaceProfileConfig;
use gpui::{Context, Window};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct QuitSaveReport {
    pub(crate) write_failed: Vec<String>,
    pub(crate) recovery_dirty: Vec<String>,
    pub(crate) recovery_dirty_slugs: Vec<String>,
}

impl QuitSaveReport {
    pub(crate) fn is_clean(&self) -> bool {
        self.write_failed.is_empty() && self.recovery_dirty.is_empty()
    }
}

#[derive(Debug, Clone)]
pub(crate) enum PendingUnloadTarget {
    Single(WorkspaceProfileConfig),
    AllCached,
}

use crate::app::CtTerminalApp;
use crate::app_context::managed_pane_key;
use crate::app_workspaces::WorkspaceRuntime;
use crate::session_retry::SaveSessionOutcome;
use crate::session_writer::{
    AutosaveJob, AutosaveJobKind, AutosaveJobResult, PendingUnloadSession,
};

pub(crate) fn dirty_recovery_workspace_label(
    workspace_name: &str,
    current_seq: u64,
    saved_seq: u64,
) -> Option<String> {
    (current_seq != saved_seq)
        .then(|| format!("{workspace_name} (recovery mode — unsaved in-RAM changes)"))
}

pub(crate) fn filter_unloadable_pane_keys(
    unloaded_keys: &[String],
    retained_keys: &HashSet<String>,
) -> Vec<String> {
    unloaded_keys
        .iter()
        .filter(|k| !retained_keys.contains(*k))
        .cloned()
        .collect()
}

pub(crate) fn flush_pending_unloads_with<F>(
    pending_unloads: &mut std::collections::HashMap<String, PendingUnloadSession>,
    recovery_workspaces: &HashSet<String>,
    writer: &crate::session_writer::SessionWriteCoordinator,
    mut exec: F,
) -> Vec<String>
where
    F: FnMut(AutosaveJob) -> AutosaveJobResult,
{
    let keys: Vec<String> = pending_unloads.keys().cloned().collect();
    let mut failed = Vec::new();
    for slug in keys {
        if recovery_workspaces.contains(&slug) {
            continue;
        }
        let Some(p) = pending_unloads.get(&slug) else {
            continue;
        };
        let job = AutosaveJob {
            ws_gen: writer.stamp_workspace(&slug),
            slug: slug.clone(),
            workspace_name: p.workspace_name.clone(),
            seq: p.seq,
            global_gen: 0,
            session: p.session.clone(),
            kind: AutosaveJobKind::CachedWorkspace,
        };
        let res = exec(job);
        if res.outcome == SaveSessionOutcome::Saved {
            pending_unloads.remove(&slug);
        } else {
            let err = res.error.as_deref().unwrap_or("write failed");
            tracing::warn!(workspace = %res.workspace_name, error = %err, "save pending unload failed");
            failed.push(res.workspace_name);
        }
    }
    failed
}

impl CtTerminalApp {
    pub(crate) fn is_cached_dirty_recovery(&self, key: &str, ws: &WorkspaceRuntime) -> bool {
        self.session_recovery_workspaces.contains(key)
            && dirty_recovery_workspace_label(
                &ws.profile_name,
                ws.session_dirty.load(Ordering::Relaxed),
                ws.session_save_retry.saved_seq,
            )
            .is_some()
    }

    pub fn unload_workspace(&mut self, workspace: &WorkspaceProfileConfig, cx: &mut Context<Self>) {
        let key = workspace_session_slug(&workspace.name, &workspace.root_path);
        if let Some(ws) = self.cached_workspaces.get(&key)
            && self.is_cached_dirty_recovery(&key, ws)
        {
            let name = ws.profile_name.clone();
            self.open_modal(
                crate::modal_keys::ActiveModal::DiscardRecoveryUnload {
                    target: PendingUnloadTarget::Single(workspace.clone()),
                    workspaces: vec![name],
                },
                None,
                cx,
            );
            return;
        }
        self.unload_workspace_confirmed(workspace, cx);
    }

    pub(crate) fn unload_workspace_confirmed(
        &mut self,
        workspace: &WorkspaceProfileConfig,
        cx: &mut Context<Self>,
    ) {
        let key = workspace_session_slug(&workspace.name, &workspace.root_path);
        let Some(ws) = self.cached_workspaces.remove(&key) else {
            return;
        };
        if let Some(job) = self.queue_pending_unload(key, &ws, cx) {
            self.dispatch_session_jobs(vec![job], None, cx);
        }
        let pane_ids: Vec<String> = ws
            .home_view
            .read(cx)
            .saved_panes(cx)
            .into_iter()
            .map(|p| p.id)
            .collect();
        self.unregister_unloaded_workspace_panes(&ws.workspace_root, &pane_ids, cx);
        ws.home_view
            .update(cx, |home, cx| home.terminate_all_without_callbacks(cx));
        ws.terminal_view
            .update(cx, |term, cx| term.terminate_all(cx));
        cx.notify();
    }

    pub fn unload_all_cached_workspaces(&mut self, cx: &mut Context<Self>) {
        if self.cached_workspaces.is_empty() {
            return;
        }
        let dirty_recovery: Vec<String> = self
            .cached_workspaces
            .iter()
            .filter(|(k, ws)| self.is_cached_dirty_recovery(k, ws))
            .map(|(_, ws)| ws.profile_name.clone())
            .collect();
        if !dirty_recovery.is_empty() {
            self.open_modal(
                crate::modal_keys::ActiveModal::DiscardRecoveryUnload {
                    target: PendingUnloadTarget::AllCached,
                    workspaces: dirty_recovery,
                },
                None,
                cx,
            );
            return;
        }
        self.unload_all_cached_confirmed(cx);
    }

    pub(crate) fn unload_all_cached_confirmed(&mut self, cx: &mut Context<Self>) {
        let drained: Vec<(String, WorkspaceRuntime)> = self.cached_workspaces.drain().collect();
        let mut jobs = Vec::new();
        for (key, ws) in drained {
            if let Some(job) = self.queue_pending_unload(key, &ws, cx) {
                jobs.push(job);
            }
            let pane_ids: Vec<String> = ws
                .home_view
                .read(cx)
                .saved_panes(cx)
                .into_iter()
                .map(|p| p.id)
                .collect();
            self.unregister_unloaded_workspace_panes(&ws.workspace_root, &pane_ids, cx);
            ws.home_view
                .update(cx, |h, cx| h.terminate_all_without_callbacks(cx));
            ws.terminal_view.update(cx, |t, cx| t.terminate_all(cx));
        }
        self.dispatch_session_jobs(jobs, None, cx);
        cx.notify();
    }

    pub(crate) fn confirm_discard_recovery_unload(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = match self.active_modal.take() {
            Some(crate::modal_keys::ActiveModal::DiscardRecoveryUnload { target, .. }) => target,
            other => {
                self.active_modal = other;
                return;
            }
        };
        self.modal_confirm_focused = false;
        match target {
            PendingUnloadTarget::Single(ws) => self.unload_workspace_confirmed(&ws, cx),
            PendingUnloadTarget::AllCached => self.unload_all_cached_confirmed(cx),
        }
        self.restore_focus_after_modal(window, cx);
        cx.notify();
    }

    pub(crate) fn terminate_cached_workspaces(&mut self, cx: &mut Context<Self>) {
        for ws in self.cached_workspaces.values() {
            ws.home_view
                .update(cx, |h, cx| h.terminate_all_without_callbacks(cx));
            ws.terminal_view.update(cx, |t, cx| t.terminate_all(cx));
        }
        self.cached_workspaces.clear();
    }

    pub(crate) fn unregister_unloaded_workspace_panes(
        &self,
        unloaded_root: &str,
        unloaded_pane_ids: &[String],
        cx: &gpui::App,
    ) {
        let unloaded_keys: Vec<String> = unloaded_pane_ids
            .iter()
            .map(|id| managed_pane_key(unloaded_root, id))
            .collect();
        let mut retained: HashSet<String> = self
            .home_view
            .read(cx)
            .saved_panes(cx)
            .into_iter()
            .map(|p| managed_pane_key(&self.workspace_root, &p.id))
            .collect();
        for w in self.cached_workspaces.values() {
            for p in w.home_view.read(cx).saved_panes(cx) {
                retained.insert(managed_pane_key(&w.workspace_root, &p.id));
            }
        }
        for key in filter_unloadable_pane_keys(&unloaded_keys, &retained) {
            self.shared_runtime.unregister_managed_pane(&key);
        }
    }

    pub(crate) fn queue_pending_unload(
        &mut self,
        key: String,
        ws: &WorkspaceRuntime,
        cx: &gpui::App,
    ) -> Option<AutosaveJob> {
        if self.is_workspace_in_session_recovery(&ws.profile_name, &ws.workspace_root) {
            return None;
        }
        let seq = ws.session_dirty.load(Ordering::Relaxed);
        let ws_gen = self.session_writer.stamp_workspace(&key);
        let session = crate::app_lifecycle::build_cached_session_state(ws, cx);
        let mut retry = ws.session_save_retry.clone();
        retry.in_flight_gen = Some(ws_gen);
        self.pending_unloads.insert(
            key.clone(),
            PendingUnloadSession {
                workspace_name: ws.profile_name.clone(),
                session: session.clone(),
                seq,
                retry,
            },
        );
        Some(AutosaveJob {
            slug: key,
            workspace_name: ws.profile_name.clone(),
            seq,
            ws_gen,
            global_gen: 0,
            session,
            kind: AutosaveJobKind::CachedWorkspace,
        })
    }
}

#[cfg(test)]
#[path = "session_unload_tests.rs"]
mod tests;
