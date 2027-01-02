use std::time::{Duration, Instant};

use ct_core::config::{save_workspace_session_with_backup, workspace_session_slug};
use gpui::{Context, Window};

use crate::app::CtTerminalApp;
use crate::session_retry::{
    SaveSessionOutcome, cached_exhausted_notice, global_retry_notice, manual_retry_notice,
};
use crate::session_writer::{AutosaveJobKind, AutosaveJobResult};

pub(crate) fn should_backup_save_recovery_workspace(
    slug: &str,
    confirmed_slugs: &[String],
    in_recovery: bool,
    current_seq: u64,
    saved_seq: u64,
) -> bool {
    in_recovery && current_seq != saved_seq && confirmed_slugs.iter().any(|s| s == slug)
}

impl CtTerminalApp {
    pub(crate) fn backup_and_save_recovery_and_quit(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let confirmed_slugs = match self.active_modal.as_ref() {
            Some(crate::modal_keys::ActiveModal::UnsavedQuit {
                recovery_dirty_slugs,
                ..
            }) => recovery_dirty_slugs.clone(),
            _ => Vec::new(),
        };
        let mut backup_errors: Vec<(String, String)> = Vec::new();
        let active_slug = workspace_session_slug(&self.profile_name, &self.workspace_root);
        let active_seq = self
            .session_dirty
            .load(std::sync::atomic::Ordering::Relaxed);
        if should_backup_save_recovery_workspace(
            &active_slug,
            &confirmed_slugs,
            self.session_recovery_workspaces.contains(&active_slug),
            active_seq,
            self.session_save_retry.saved_seq,
        ) {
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
            match save_workspace_session_with_backup(&s) {
                Ok(_) => {
                    self.session_recovery_workspaces.remove(&active_slug);
                    self.session_save_retry.record_success(active_seq);
                }
                Err(err) => {
                    tracing::warn!(
                        workspace = %self.profile_name,
                        error = %err,
                        "backup & save recovery failed"
                    );
                    backup_errors.push((active_slug, format!("{}: {err}", self.profile_name)));
                }
            }
        }
        let cached_keys: Vec<String> = self.cached_workspaces.keys().cloned().collect();
        for key in cached_keys {
            let Some(w) = self.cached_workspaces.get(&key) else {
                continue;
            };
            let seq = w.session_dirty.load(std::sync::atomic::Ordering::Relaxed);
            if !should_backup_save_recovery_workspace(
                &key,
                &confirmed_slugs,
                self.session_recovery_workspaces.contains(&key),
                seq,
                w.session_save_retry.saved_seq,
            ) {
                continue;
            }
            let ws_name = w.profile_name.clone();
            let s = crate::app_lifecycle::build_cached_session_state(w, cx);
            match save_workspace_session_with_backup(&s) {
                Ok(_) => {
                    self.session_recovery_workspaces.remove(&key);
                    if let Some(w_mut) = self.cached_workspaces.get_mut(&key) {
                        w_mut.session_save_retry.record_success(seq);
                    }
                }
                Err(err) => {
                    tracing::warn!(
                        workspace = %ws_name,
                        error = %err,
                        "backup & save cached recovery failed"
                    );
                    backup_errors.push((key, format!("{ws_name}: {err}")));
                }
            }
        }
        if !backup_errors.is_empty() {
            let summary: Vec<&str> = backup_errors.iter().map(|(_, m)| m.as_str()).collect();
            self.transient_notice = Some((
                format!("Backup & Save failed — {}", summary.join(" | ")),
                Instant::now() + Duration::from_secs(8),
            ));
        }
        self.try_save_and_quit_with_backup_errors(backup_errors, window, cx);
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
