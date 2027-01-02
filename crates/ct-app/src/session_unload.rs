use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use crate::app::CtTerminalApp;
use crate::app_workspaces::WorkspaceRuntime;
use crate::session_retry::{
    SaveSessionOutcome, cached_exhausted_notice, global_retry_notice, manual_retry_notice,
};
use crate::session_writer::{
    AutosaveJob, AutosaveJobKind, AutosaveJobResult, PendingUnloadSession,
};

impl CtTerminalApp {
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

    pub(crate) fn apply_pending_unload_result(
        &mut self,
        res: &AutosaveJobResult,
        ws_stale: bool,
        now: Instant,
        notices: &mut Vec<String>,
    ) -> bool {
        let Some(p) = self.pending_unloads.get_mut(&res.slug) else {
            return false;
        };
        p.retry.clear_in_flight(res.ws_gen);
        if !ws_stale {
            if res.outcome == SaveSessionOutcome::Saved {
                self.pending_unloads.remove(&res.slug);
            } else {
                self.global_session_protected = true;
                let wait = p.retry.record_failure(res.seq, now);
                let err = res.error.as_deref().unwrap_or("write failed");
                notices.push(match wait {
                    Some(d) => format!(
                        "Unload save failed for '{}' (retrying in {}s): {err}",
                        res.workspace_name,
                        d.as_secs()
                    ),
                    None => cached_exhausted_notice(&res.workspace_name, err),
                });
            }
        }
        true
    }

    pub(crate) fn apply_global_result(
        &mut self,
        res: &AutosaveJobResult,
        now: Instant,
        notices: &mut Vec<String>,
    ) {
        if res.outcome == SaveSessionOutcome::Saved {
            self.global_session_retry.record_success(0);
            if res.global_lifted {
                self.global_session_protected = false;
            }
        } else {
            let wait = self.global_session_retry.record_failure(0, now);
            if let Some(err) = res.error.as_deref() {
                notices.push(global_retry_notice(&res.workspace_name, wait, err));
            } else if wait.is_none() {
                notices.push(global_retry_notice(
                    &res.workspace_name,
                    None,
                    "previous workspace session is still protected",
                ));
            }
        }
    }

    pub(crate) fn apply_manual_retry_feedback(
        &mut self,
        ws_name: &str,
        results: &[AutosaveJobResult],
    ) -> bool {
        let Some(active) = results
            .iter()
            .find(|r| matches!(r.kind, AutosaveJobKind::ActiveWorkspace { .. }))
        else {
            return false;
        };
        if self.session_writer.is_manual_result_stale(active) {
            return false;
        }
        let cached_failed = results.iter().any(|r| {
            r.kind == AutosaveJobKind::CachedWorkspace
                && !self.session_writer.is_manual_result_stale(r)
                && r.outcome == SaveSessionOutcome::Failed
        });
        let effective = if active.outcome == SaveSessionOutcome::Saved && cached_failed {
            SaveSessionOutcome::Failed
        } else {
            active.outcome
        };
        let now = Instant::now();
        if let Some(msg) = manual_retry_notice(effective, ws_name) {
            self.transient_notice = Some((msg, now + Duration::from_secs(5)));
            true
        } else if active.outcome == SaveSessionOutcome::Saved && cached_failed {
            self.transient_notice = Some((
                "Saved active workspace, but a cached workspace still failed to save (retrying)."
                    .to_string(),
                now + Duration::from_secs(6),
            ));
            true
        } else {
            false
        }
    }
}
