use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use ct_core::config::{
    save_session_with_policy, save_workspace_session_guarded, try_recover_global_session,
    workspace_session_slug,
};
use ct_core::config_types::SessionState;
use gpui::App;

use crate::app::CtTerminalApp;
use crate::app_lifecycle::{build_cached_session_state, build_session_state};
use crate::session_retry::{SaveSessionOutcome, manual_retry_notice};

pub(crate) enum AutosaveJobKind {
    CachedWorkspace,
    ActiveWorkspace { global_protected: bool },
    GlobalOnly,
}

pub(crate) struct AutosaveJob {
    pub(crate) slug: String,
    pub(crate) workspace_name: String,
    pub(crate) seq: u64,
    pub(crate) session: SessionState,
    pub(crate) kind: AutosaveJobKind,
}

pub(crate) struct AutosaveJobResult {
    pub(crate) slug: String,
    pub(crate) workspace_name: String,
    pub(crate) seq: u64,
    pub(crate) kind: AutosaveJobKind,
    pub(crate) outcome: SaveSessionOutcome,
    pub(crate) error: Option<String>,
    pub(crate) global_lifted: bool,
}

pub(crate) fn run_autosave_batch(jobs: Vec<AutosaveJob>) -> Vec<AutosaveJobResult> {
    let mut results = Vec::with_capacity(jobs.len());
    for job in jobs {
        let (outcome, error, global_lifted) = match job.kind {
            AutosaveJobKind::CachedWorkspace => {
                match save_workspace_session_guarded(&job.session, false) {
                    Ok(()) => (SaveSessionOutcome::Saved, None, false),
                    Err(err) => (SaveSessionOutcome::Failed, Some(err.to_string()), false),
                }
            }
            AutosaveJobKind::ActiveWorkspace { global_protected } => {
                match save_session_with_policy(&job.session, false, global_protected) {
                    Ok(()) if !global_protected => (SaveSessionOutcome::Saved, None, false),
                    Ok(()) => match try_recover_global_session(&job.session) {
                        Ok(true) => (SaveSessionOutcome::Saved, None, true),
                        Ok(false) => (SaveSessionOutcome::SavedLocalGlobalPending, None, false),
                        Err(err) => (
                            SaveSessionOutcome::SavedLocalGlobalPending,
                            Some(err.to_string()),
                            false,
                        ),
                    },
                    Err(err) => (SaveSessionOutcome::Failed, Some(err.to_string()), false),
                }
            }
            AutosaveJobKind::GlobalOnly => match try_recover_global_session(&job.session) {
                Ok(true) => (SaveSessionOutcome::Saved, None, true),
                Ok(false) => (SaveSessionOutcome::SavedLocalGlobalPending, None, false),
                Err(err) => (
                    SaveSessionOutcome::SavedLocalGlobalPending,
                    Some(err.to_string()),
                    false,
                ),
            },
        };
        results.push(AutosaveJobResult {
            slug: job.slug,
            workspace_name: job.workspace_name,
            seq: job.seq,
            kind: job.kind,
            outcome,
            error,
            global_lifted,
        });
    }
    results
}

impl CtTerminalApp {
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
            let session = build_cached_session_state(w, cx);
            jobs.push(AutosaveJob {
                slug,
                workspace_name: w.profile_name.clone(),
                seq,
                session,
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
                    jobs.push(AutosaveJob {
                        slug: active_slug,
                        workspace_name: self.profile_name.clone(),
                        seq,
                        session,
                        kind: AutosaveJobKind::ActiveWorkspace {
                            global_protected: self.global_session_protected,
                        },
                    });
                } else {
                    self.global_session_retry.in_flight = true;
                    jobs.push(AutosaveJob {
                        slug: active_slug,
                        workspace_name: self.profile_name.clone(),
                        seq,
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
        let mut notify = false;

        for res in results {
            match res.kind {
                AutosaveJobKind::GlobalOnly => {
                    self.global_session_retry.in_flight = false;
                    if res.global_lifted {
                        self.global_session_protected = false;
                        self.global_session_retry.record_success(0);
                    } else if let Some(err) = res.error {
                        let wait = self.global_session_retry.record_failure(0, now);
                        let msg = crate::session_retry::global_retry_notice(
                            &res.workspace_name,
                            wait,
                            &err,
                        );
                        self.transient_notice = Some((msg, now + Duration::from_secs(6)));
                        notify = true;
                    } else {
                        self.global_session_retry.record_failure(0, now);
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
                                    let msg = crate::session_retry::global_retry_notice(
                                        &res.workspace_name,
                                        wait,
                                        &err,
                                    );
                                    self.transient_notice =
                                        Some((msg, now + Duration::from_secs(6)));
                                    notify = true;
                                }
                            }
                            SaveSessionOutcome::Failed => {
                                self.global_session_protected = true;
                                let wait = t.record_failure(res.seq, now);
                                let err = res.error.unwrap_or_else(|| "write failed".into());
                                let msg = crate::session_retry::active_retry_notice(wait, &err);
                                self.transient_notice = Some((msg, now + Duration::from_secs(6)));
                                notify = true;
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
                        if res.outcome == SaveSessionOutcome::Saved {
                            t.record_success(res.seq);
                        } else {
                            self.global_session_protected = true;
                            let wait = t.record_failure(res.seq, now);
                            if wait.is_none() {
                                let err = res.error.unwrap_or_else(|| "write failed".into());
                                let msg = crate::session_retry::cached_exhausted_notice(
                                    &res.workspace_name,
                                    &err,
                                );
                                self.transient_notice = Some((msg, now + Duration::from_secs(8)));
                                notify = true;
                            }
                        }
                    }
                }
            }
        }
        notify
    }
}
