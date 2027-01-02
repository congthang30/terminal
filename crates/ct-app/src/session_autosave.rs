use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use ct_core::config::workspace_session_slug;
use gpui::App;

use crate::app::CtTerminalApp;
use crate::app_lifecycle::{build_cached_session_state, build_session_state};
use crate::session_retry::{
    SaveSessionOutcome, active_retry_notice, aggregate_notices, cached_exhausted_notice,
    global_retry_notice, manual_retry_notice,
};
use crate::session_writer::{AutosaveJob, AutosaveJobKind, AutosaveJobResult};

impl CtTerminalApp {
    pub(crate) fn flush_cached_sessions_now(&mut self, now: Instant, cx: &App) -> bool {
        let mut all_ok = true;
        let mut notices: Vec<String> = Vec::new();
        for w in self.cached_workspaces.values_mut() {
            let slug = workspace_session_slug(&w.profile_name, &w.workspace_root);
            if self.session_recovery_workspaces.contains(&slug) {
                continue;
            }
            let seq = w.session_dirty.load(Ordering::Relaxed);
            if !w.session_save_retry.should_attempt(seq, now) {
                continue;
            }
            let job = AutosaveJob {
                ws_gen: self.session_writer.stamp_workspace(&slug),
                slug,
                workspace_name: w.profile_name.clone(),
                seq,
                global_gen: 0,
                session: build_cached_session_state(w, cx),
                kind: AutosaveJobKind::CachedWorkspace,
            };
            let res = self.session_writer.execute_job(job);
            if res.outcome == SaveSessionOutcome::Saved {
                w.session_save_retry.record_success(seq);
            } else {
                self.global_session_protected = true;
                let err = res.error.unwrap_or_else(|| "write failed".into());
                if w.session_save_retry.record_failure(seq, now).is_none() {
                    notices.push(cached_exhausted_notice(&w.profile_name, &err));
                }
                tracing::warn!(workspace = %w.profile_name, error = %err, "cached save failed");
                all_ok = false;
            }
        }
        if let Some(combined) = aggregate_notices(&notices) {
            self.transient_notice = Some((combined, now + Duration::from_secs(8)));
        }
        all_ok
    }

    pub(crate) fn retry_save_session_now(&mut self, cx: &App) {
        self.session_save_retry.reset_for_manual_retry();
        self.global_session_retry.reset_for_manual_retry();
        for w in self.cached_workspaces.values_mut() {
            w.session_save_retry.reset_for_manual_retry();
        }
        let cached_ok = self.flush_cached_sessions_now(Instant::now(), cx);
        let outcome = self.save_session_now(cx);
        let effective = if outcome == SaveSessionOutcome::Saved && !cached_ok {
            SaveSessionOutcome::Failed
        } else {
            outcome
        };
        if let Some(msg) = manual_retry_notice(effective, &self.profile_name) {
            self.transient_notice = Some((msg, Instant::now() + Duration::from_secs(5)));
        } else if outcome == SaveSessionOutcome::Saved && !cached_ok {
            self.transient_notice = Some((
                "Saved active workspace, but a cached workspace still failed to save (retrying)."
                    .to_string(),
                Instant::now() + Duration::from_secs(6),
            ));
        }
    }

    pub(crate) fn collect_due_autosave_jobs(&mut self, cx: &App) -> Vec<AutosaveJob> {
        let now = Instant::now();
        let mut jobs = Vec::new();

        // 1. Collect cached workspaces first so local recovery happens before global recovery.
        for w in self.cached_workspaces.values_mut() {
            let slug = workspace_session_slug(&w.profile_name, &w.workspace_root);
            if self.session_recovery_workspaces.contains(&slug) {
                continue;
            }
            let seq = w.session_dirty.load(Ordering::Relaxed);
            if !w.session_save_retry.should_attempt(seq, now) {
                continue;
            }
            w.session_save_retry.in_flight = true;
            let ws_gen = self.session_writer.stamp_workspace(&slug);
            jobs.push(AutosaveJob {
                slug,
                workspace_name: w.profile_name.clone(),
                seq,
                ws_gen,
                global_gen: 0,
                session: build_cached_session_state(w, cx),
                kind: AutosaveJobKind::CachedWorkspace,
            });
        }

        // 2. Collect active workspace if dirty or if global session.toml recovery is due.
        let active_slug = workspace_session_slug(&self.profile_name, &self.workspace_root);
        if !self.session_recovery_workspaces.contains(&active_slug) {
            let seq = self.session_dirty.load(Ordering::Relaxed);
            let active_due = self.session_save_retry.should_attempt(seq, now);
            let global_due =
                self.global_session_protected && self.global_session_retry.should_attempt(0, now);
            if active_due || global_due {
                let session = build_session_state(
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
                if active_due {
                    self.session_save_retry.in_flight = true;
                    if self.global_session_protected {
                        self.global_session_retry.in_flight = true;
                    }
                    let ws_gen = self.session_writer.stamp_workspace(&active_slug);
                    let global_gen = self.session_writer.stamp_global();
                    jobs.push(AutosaveJob {
                        slug: active_slug,
                        workspace_name: self.profile_name.clone(),
                        seq,
                        ws_gen,
                        global_gen,
                        session,
                        kind: AutosaveJobKind::ActiveWorkspace {
                            global_protected: self.global_session_protected,
                        },
                    });
                } else {
                    self.global_session_retry.in_flight = true;
                    let global_gen = self.session_writer.stamp_global();
                    jobs.push(AutosaveJob {
                        slug: active_slug,
                        workspace_name: self.profile_name.clone(),
                        seq,
                        ws_gen: 0,
                        global_gen,
                        session,
                        kind: AutosaveJobKind::GlobalOnly,
                    });
                }
            }
        }
        jobs
    }

    pub(crate) fn apply_autosave_results(&mut self, results: Vec<AutosaveJobResult>) -> bool {
        let now = Instant::now();
        let active_slug = workspace_session_slug(&self.profile_name, &self.workspace_root);
        let mut notices: Vec<String> = Vec::new();

        for res in results {
            match res.kind {
                AutosaveJobKind::GlobalOnly => {
                    self.global_session_retry.in_flight = false;
                    if res.stale {
                        continue;
                    }
                    if res.global_lifted {
                        self.global_session_protected = false;
                        self.global_session_retry.record_success(0);
                    } else {
                        let wait = self.global_session_retry.record_failure(0, now);
                        if let Some(err) = res.error {
                            notices.push(global_retry_notice(&res.workspace_name, wait, &err));
                        } else if wait.is_none() {
                            notices.push(global_retry_notice(
                                &res.workspace_name,
                                None,
                                "previous workspace session is still protected",
                            ));
                        }
                    }
                }
                AutosaveJobKind::ActiveWorkspace { global_protected } => {
                    if global_protected {
                        self.global_session_retry.in_flight = false;
                    }
                    let tracker = if res.slug == active_slug {
                        Some(&mut self.session_save_retry)
                    } else {
                        self.cached_workspaces
                            .get_mut(&res.slug)
                            .map(|w| &mut w.session_save_retry)
                    };
                    if let Some(t) = tracker {
                        t.in_flight = false;
                        if res.stale {
                            continue;
                        }
                        match res.outcome {
                            SaveSessionOutcome::Saved => {
                                t.record_success(res.seq);
                                self.global_session_retry.record_success(0);
                                if res.global_lifted {
                                    self.global_session_protected = false;
                                }
                            }
                            SaveSessionOutcome::SavedLocalGlobalPending => {
                                t.record_success(res.seq);
                                let wait = self.global_session_retry.record_failure(0, now);
                                if let Some(err) = res.error {
                                    notices.push(global_retry_notice(
                                        &res.workspace_name,
                                        wait,
                                        &err,
                                    ));
                                } else if wait.is_none() {
                                    notices.push(global_retry_notice(
                                        &res.workspace_name,
                                        None,
                                        "previous workspace session is still protected",
                                    ));
                                }
                            }
                            SaveSessionOutcome::Failed => {
                                self.global_session_protected = true;
                                let wait = t.record_failure(res.seq, now);
                                let err = res.error.unwrap_or_else(|| "write failed".into());
                                notices.push(active_retry_notice(wait, &err));
                            }
                            SaveSessionOutcome::BlockedByRecovery => {}
                        }
                    }
                }
                AutosaveJobKind::CachedWorkspace => {
                    let tracker = if res.slug == active_slug {
                        Some(&mut self.session_save_retry)
                    } else {
                        self.cached_workspaces
                            .get_mut(&res.slug)
                            .map(|w| &mut w.session_save_retry)
                    };
                    if let Some(t) = tracker {
                        t.in_flight = false;
                        if res.stale {
                            continue;
                        }
                        if res.outcome == SaveSessionOutcome::Saved {
                            t.record_success(res.seq);
                        } else {
                            self.global_session_protected = true;
                            let wait = t.record_failure(res.seq, now);
                            if wait.is_none() {
                                let err = res.error.unwrap_or_else(|| "write failed".into());
                                notices.push(cached_exhausted_notice(&res.workspace_name, &err));
                            }
                        }
                    }
                }
            }
        }
        if let Some(combined) = aggregate_notices(&notices) {
            self.transient_notice = Some((combined, now + Duration::from_secs(8)));
            return true;
        }
        false
    }
}
