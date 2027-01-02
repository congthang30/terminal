use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use ct_core::config::workspace_session_slug;
use gpui::{App, Context};

use crate::app::CtTerminalApp;
use crate::app_lifecycle::{build_cached_session_state, build_session_state};
use crate::session_retry::{
    SaveSessionOutcome, active_retry_notice, aggregate_notices, cached_exhausted_notice,
    manual_retry_notice,
};
use crate::session_writer::{AutosaveJob, AutosaveJobKind, AutosaveJobResult};

impl CtTerminalApp {
    pub(crate) fn dispatch_session_jobs(
        &self,
        jobs: Vec<AutosaveJob>,
        manual_workspace: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if jobs.is_empty() {
            return;
        }
        let writer = Arc::clone(&self.session_writer);
        cx.spawn(async move |this, cx| {
            let results = cx
                .background_executor()
                .spawn(async move { writer.execute_batch(jobs) })
                .await;
            if let Err(err) = this.update(cx, |app, cx| {
                let mut notify = app.apply_autosave_results(&results);
                if let Some(ws_name) = manual_workspace
                    && app.apply_manual_retry_feedback(&ws_name, &results)
                {
                    notify = true;
                }
                if notify {
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "window closed before autosave callback");
            }
        })
        .detach();
    }

    pub(crate) fn save_active_session_async(&mut self, cx: &mut Context<Self>) {
        let slug = workspace_session_slug(&self.profile_name, &self.workspace_root);
        if self.session_recovery_workspaces.contains(&slug) {
            return;
        }
        let job = self.build_active_autosave_job(slug, cx);
        self.dispatch_session_jobs(vec![job], None, cx);
    }

    pub(crate) fn retry_save_session_now(&mut self, cx: &mut Context<Self>) {
        self.session_save_retry.reset_for_manual_retry();
        self.global_session_retry.reset_for_manual_retry();
        for w in self.cached_workspaces.values_mut() {
            w.session_save_retry.reset_for_manual_retry();
        }
        for p in self.pending_unloads.values_mut() {
            p.retry.reset_for_manual_retry();
        }
        let active_slug = workspace_session_slug(&self.profile_name, &self.workspace_root);
        if self.session_recovery_workspaces.contains(&active_slug) {
            if let Some(msg) =
                manual_retry_notice(SaveSessionOutcome::BlockedByRecovery, &self.profile_name)
            {
                self.transient_notice = Some((msg, Instant::now() + Duration::from_secs(5)));
            }
            return;
        }
        let mut jobs = self.collect_cached_autosave_jobs(Instant::now(), cx, true);
        jobs.push(self.build_active_autosave_job(active_slug, cx));
        self.dispatch_session_jobs(jobs, Some(self.profile_name.clone()), cx);
    }

    fn build_active_autosave_job(&mut self, slug: String, cx: &App) -> AutosaveJob {
        let seq = self.session_dirty.load(Ordering::Relaxed);
        let ws_gen = self.session_writer.stamp_workspace(&slug);
        let global_gen = self.session_writer.stamp_global();
        self.session_save_retry.in_flight_gen = Some(ws_gen);
        self.global_session_retry.in_flight_gen = Some(global_gen);
        AutosaveJob {
            slug,
            workspace_name: self.profile_name.clone(),
            seq,
            ws_gen,
            global_gen,
            session: self.snapshot_active_session(cx),
            kind: AutosaveJobKind::ActiveWorkspace {
                global_protected: self.global_session_protected,
            },
        }
    }

    fn snapshot_active_session(&self, cx: &App) -> ct_core::config_types::SessionState {
        build_session_state(
            &self.profile_name,
            &self.workspace_root,
            self.font_size,
            &self.theme_id,
            &self.home_view,
            &self.terminal_view,
            &self.review_view,
            Some(self.agents_view.read(cx).export_context_state(cx)),
            cx,
        )
    }

    fn collect_cached_autosave_jobs(
        &mut self,
        now: Instant,
        cx: &App,
        force_dirty_only: bool,
    ) -> Vec<AutosaveJob> {
        let mut jobs = Vec::new();
        for w in self.cached_workspaces.values_mut() {
            let slug = workspace_session_slug(&w.profile_name, &w.workspace_root);
            if self.session_recovery_workspaces.contains(&slug) {
                continue;
            }
            let seq = w.session_dirty.load(Ordering::Relaxed);
            let due = if force_dirty_only {
                seq != w.session_save_retry.saved_seq || w.session_save_retry.pending_retry
            } else {
                w.session_save_retry.should_attempt(seq, now)
            };
            if !due {
                continue;
            }
            let ws_gen = self.session_writer.stamp_workspace(&slug);
            w.session_save_retry.in_flight_gen = Some(ws_gen);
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
        for (slug, p) in &mut self.pending_unloads {
            if self.session_recovery_workspaces.contains(slug) {
                continue;
            }
            let due = if force_dirty_only {
                p.retry.in_flight_gen.is_none()
            } else {
                p.retry.should_attempt(p.seq, now)
            };
            if !due {
                continue;
            }
            let ws_gen = self.session_writer.stamp_workspace(slug);
            p.retry.in_flight_gen = Some(ws_gen);
            jobs.push(AutosaveJob {
                slug: slug.clone(),
                workspace_name: p.workspace_name.clone(),
                seq: p.seq,
                ws_gen,
                global_gen: 0,
                session: p.session.clone(),
                kind: AutosaveJobKind::CachedWorkspace,
            });
        }
        jobs
    }

    pub(crate) fn collect_due_autosave_jobs(&mut self, cx: &App) -> Vec<AutosaveJob> {
        let now = Instant::now();
        let mut jobs = self.collect_cached_autosave_jobs(now, cx, false);
        let active_slug = workspace_session_slug(&self.profile_name, &self.workspace_root);
        if self.session_recovery_workspaces.contains(&active_slug) {
            return jobs;
        }
        let seq = self.session_dirty.load(Ordering::Relaxed);
        let active_due = self.session_save_retry.should_attempt(seq, now);
        let global_due =
            self.global_session_protected && self.global_session_retry.should_attempt(0, now);
        if !active_due && !global_due {
            return jobs;
        }
        if active_due {
            jobs.push(self.build_active_autosave_job(active_slug, cx));
        } else {
            let global_gen = self.session_writer.stamp_global();
            self.global_session_retry.in_flight_gen = Some(global_gen);
            jobs.push(AutosaveJob {
                slug: active_slug,
                workspace_name: self.profile_name.clone(),
                seq,
                ws_gen: 0,
                global_gen,
                session: self.snapshot_active_session(cx),
                kind: AutosaveJobKind::GlobalOnly,
            });
        }
        jobs
    }

    pub(crate) fn apply_autosave_results(&mut self, results: &[AutosaveJobResult]) -> bool {
        let now = Instant::now();
        let active_slug = workspace_session_slug(&self.profile_name, &self.workspace_root);
        let mut notices: Vec<String> = Vec::new();
        for res in results {
            let ws_stale = res.stale
                || self
                    .session_writer
                    .is_workspace_stale(&res.slug, res.ws_gen);
            let global_stale = res.stale || self.session_writer.is_global_stale(res.global_gen);
            match res.kind {
                AutosaveJobKind::GlobalOnly => {
                    self.global_session_retry.clear_in_flight(res.global_gen);
                    if !global_stale {
                        self.apply_global_result(res, now, &mut notices);
                    }
                }
                AutosaveJobKind::ActiveWorkspace { .. } => {
                    self.global_session_retry.clear_in_flight(res.global_gen);
                    let tracker = if res.slug == active_slug {
                        Some(&mut self.session_save_retry)
                    } else {
                        self.cached_workspaces
                            .get_mut(&res.slug)
                            .map(|w| &mut w.session_save_retry)
                    };
                    if let Some(t) = tracker {
                        t.clear_in_flight(res.ws_gen);
                        if !ws_stale {
                            match res.outcome {
                                SaveSessionOutcome::Saved
                                | SaveSessionOutcome::SavedLocalGlobalPending => {
                                    t.record_success(res.seq);
                                }
                                SaveSessionOutcome::Failed => {
                                    self.global_session_protected = true;
                                    let wait = t.record_failure(res.seq, now);
                                    let err = res.error.as_deref().unwrap_or("write failed");
                                    notices.push(active_retry_notice(wait, err));
                                }
                                SaveSessionOutcome::BlockedByRecovery => {}
                            }
                        }
                    }
                    if !global_stale && res.outcome != SaveSessionOutcome::BlockedByRecovery {
                        if res.outcome == SaveSessionOutcome::Failed {
                            self.global_session_protected = true;
                            self.global_session_retry.record_failure(0, now);
                        } else {
                            self.apply_global_result(res, now, &mut notices);
                        }
                    }
                }
                AutosaveJobKind::CachedWorkspace => {
                    if self.apply_pending_unload_result(res, ws_stale, now, &mut notices) {
                        continue;
                    }
                    let tracker = if res.slug == active_slug {
                        Some(&mut self.session_save_retry)
                    } else {
                        self.cached_workspaces
                            .get_mut(&res.slug)
                            .map(|w| &mut w.session_save_retry)
                    };
                    if let Some(t) = tracker {
                        t.clear_in_flight(res.ws_gen);
                        if !ws_stale {
                            if res.outcome == SaveSessionOutcome::Saved {
                                t.record_success(res.seq);
                            } else {
                                self.global_session_protected = true;
                                if t.record_failure(res.seq, now).is_none() {
                                    let err = res.error.as_deref().unwrap_or("write failed");
                                    notices.push(cached_exhausted_notice(&res.workspace_name, err));
                                }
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
