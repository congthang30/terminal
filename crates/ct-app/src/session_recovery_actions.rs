use std::time::{Duration, Instant};

use ct_core::config::{save_workspace_session_with_backup, workspace_session_slug};
use gpui::{Context, Window};

use crate::app::CtTerminalApp;
use crate::session_retry::{
    SaveSessionOutcome, cached_exhausted_notice, global_retry_notice, manual_retry_notice,
};
use crate::session_writer::{AutosaveJobKind, AutosaveJobResult};

impl CtTerminalApp {
    pub(crate) fn backup_and_save_recovery_and_quit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active_slug = workspace_session_slug(&self.profile_name, &self.workspace_root);
        if self.session_recovery_workspaces.contains(&active_slug) {
            let s = crate::app_lifecycle::build_session_state(
                &self.profile_name,
                &self.workspace_root,
                self.font_size,
                &self.theme_id,
                &self.home_view,
                &self.terminal_view,
                &self.review_view,
                Some(self.agents_view.read(cx).export_context_state(cx)),
                cx,
            );
            if save_workspace_session_with_backup(&s).is_ok() {
                self.session_recovery_workspaces.remove(&active_slug);
            }
        }
        let cached_keys: Vec<String> = self.cached_workspaces.keys().cloned().collect();
        for key in cached_keys {
            if !self.session_recovery_workspaces.contains(&key) {
                continue;
            }
            if let Some(w) = self.cached_workspaces.get(&key) {
                let s = crate::app_lifecycle::build_cached_session_state(w, cx);
                if save_workspace_session_with_backup(&s).is_ok() {
                    self.session_recovery_workspaces.remove(&key);
                }
            }
        }
        self.try_save_and_quit(window, cx);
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
