use ct_core::config_types::{SavedContextState, SessionState};
use gpui::{App, Context, Entity};

use crate::app::CtTerminalApp;
use crate::home_view::HomeView;
use crate::session_retry::{
    SaveSessionOutcome, active_retry_notice, global_retry_notice, manual_retry_notice,
};
use crate::session_writer::{AutosaveJob, AutosaveJobKind, AutosaveJobResult};
use crate::views::{review_view::ReviewView, terminal_view::TerminalView};

impl CtTerminalApp {
    pub(crate) fn start_sysstats() -> (
        ct_core::sysstats::SysStatsHandle,
        std::sync::Arc<std::sync::Mutex<ct_core::sysstats::SysStatsSnapshot>>,
    ) {
        let mut handle = ct_core::sysstats::SysStatsHandle::new();
        let latest = std::sync::Arc::new(std::sync::Mutex::new(handle.snapshot()));
        let sink = std::sync::Arc::clone(&latest);
        handle.start_poller(move |snap| {
            if let Ok(mut guard) = sink.lock() {
                *guard = snap;
            }
        });
        (handle, latest)
    }

    pub(crate) fn startup_recovery_notice(
        config_err: Option<&str>,
        session_warning: Option<&str>,
    ) -> Option<(String, std::time::Instant)> {
        let msg = config_err
            .map(|err| format!("Config error (using defaults): {err}"))
            .or_else(|| session_warning.map(str::to_string))?;
        Some((
            msg,
            std::time::Instant::now() + std::time::Duration::from_secs(6),
        ))
    }

    pub(crate) fn is_workspace_in_session_recovery(&self, name: &str, root: &str) -> bool {
        self.session_recovery_workspaces
            .contains(&ct_core::config::workspace_session_slug(name, root))
    }

    pub(crate) fn cached_busy_panes(&self, cx: &App) -> usize {
        self.cached_workspaces
            .values()
            .map(|w| {
                w.home_view.read(cx).busy_pane_count(cx)
                    + w.terminal_view.read(cx).busy_pane_count(cx)
            })
            .sum()
    }

    pub(crate) fn save_all_sessions_now(&mut self, cx: &App) {
        for w in self.cached_workspaces.values() {
            let slug = ct_core::config::workspace_session_slug(&w.profile_name, &w.workspace_root);
            if self.session_recovery_workspaces.contains(&slug) {
                continue;
            }
            let job = AutosaveJob {
                ws_gen: self.session_writer.stamp_workspace(&slug),
                slug,
                workspace_name: w.profile_name.clone(),
                seq: w.session_dirty.load(std::sync::atomic::Ordering::Relaxed),
                global_gen: 0,
                session: build_cached_session_state(w, cx),
                kind: AutosaveJobKind::CachedWorkspace,
            };
            if let Some(err) = self.session_writer.execute_job(job).error {
                tracing::warn!(error = %err, "save cached failed");
            }
        }
        self.save_session_now(cx);
    }

    pub(crate) fn save_session_now(&mut self, cx: &App) -> SaveSessionOutcome {
        let current_seq = self
            .session_dirty
            .load(std::sync::atomic::Ordering::Relaxed);
        let slug =
            ct_core::config::workspace_session_slug(&self.profile_name, &self.workspace_root);
        if self.session_recovery_workspaces.contains(&slug) {
            return SaveSessionOutcome::BlockedByRecovery;
        }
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
        let job = AutosaveJob {
            ws_gen: self.session_writer.stamp_workspace(&slug),
            global_gen: self.session_writer.stamp_global(),
            slug,
            workspace_name: self.profile_name.clone(),
            seq: current_seq,
            session,
            kind: AutosaveJobKind::ActiveWorkspace {
                global_protected: self.global_session_protected,
            },
        };
        let res = self.session_writer.execute_job(job);
        let now = std::time::Instant::now();
        match res.outcome {
            SaveSessionOutcome::Saved => {
                self.session_save_retry.record_success(current_seq);
                self.global_session_retry.record_success(0);
                if res.global_lifted {
                    self.global_session_protected = false;
                }
                SaveSessionOutcome::Saved
            }
            SaveSessionOutcome::SavedLocalGlobalPending => {
                self.session_save_retry.record_success(current_seq);
                let wait = self.global_session_retry.record_failure(0, now);
                if let Some(err) = res.error {
                    let msg = global_retry_notice(&self.profile_name, wait, &err);
                    self.transient_notice = Some((msg, now + std::time::Duration::from_secs(6)));
                    tracing::warn!(error = %err, "failed to update global session.toml");
                } else if wait.is_none() {
                    let msg = global_retry_notice(
                        &self.profile_name,
                        None,
                        "previous workspace session is still protected",
                    );
                    self.transient_notice = Some((msg, now + std::time::Duration::from_secs(8)));
                }
                SaveSessionOutcome::SavedLocalGlobalPending
            }
            SaveSessionOutcome::Failed => {
                self.global_session_protected = true;
                let next_wait = self.session_save_retry.record_failure(current_seq, now);
                self.global_session_retry.record_failure(0, now);
                let err = res.error.unwrap_or_else(|| "write failed".into());
                self.transient_notice = Some((
                    active_retry_notice(next_wait, &err),
                    now + std::time::Duration::from_secs(6),
                ));
                tracing::warn!(error = %err, "failed to save session; protecting global session");
                SaveSessionOutcome::Failed
            }
            SaveSessionOutcome::BlockedByRecovery => SaveSessionOutcome::BlockedByRecovery,
        }
    }

    pub(crate) fn terminate_cached_workspaces(&mut self, cx: &mut Context<Self>) {
        for ws in self.cached_workspaces.values() {
            ws.home_view.update(cx, |h, cx| h.terminate_all(cx));
            ws.terminal_view.update(cx, |t, cx| t.terminate_all(cx));
        }
        self.cached_workspaces.clear();
    }

    pub(crate) fn apply_manual_retry_feedback(
        &mut self,
        ws_name: &str,
        results: &[AutosaveJobResult],
    ) {
        let cached_failed = results.iter().any(|r| {
            r.kind == AutosaveJobKind::CachedWorkspace && r.outcome == SaveSessionOutcome::Failed
        });
        let active_outcome = results
            .iter()
            .find(|r| matches!(r.kind, AutosaveJobKind::ActiveWorkspace { .. }))
            .map_or(SaveSessionOutcome::Saved, |r| r.outcome);
        let effective = if active_outcome == SaveSessionOutcome::Saved && cached_failed {
            SaveSessionOutcome::Failed
        } else {
            active_outcome
        };
        let now = std::time::Instant::now();
        if let Some(msg) = manual_retry_notice(effective, ws_name) {
            self.transient_notice = Some((msg, now + std::time::Duration::from_secs(5)));
        } else if active_outcome == SaveSessionOutcome::Saved && cached_failed {
            self.transient_notice = Some((
                "Saved active workspace, but a cached workspace still failed to save (retrying)."
                    .to_string(),
                now + std::time::Duration::from_secs(6),
            ));
        }
    }

    pub(crate) fn start_background_timers(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let mut tick_count: u64 = 0;
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
                tick_count = tick_count.wrapping_add(1);
                let keep_going = this.update(cx, |app, cx| {
                    app.clock_hhmm = ct_core::pty::platform::local_clock_hhmm();
                    if tick_count % 2 == 1 {
                        app.poll_agents_now(cx);
                        app.poll_context_sync_now(cx);
                    }
                    cx.notify();
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(350))
                    .await;
                let batch = this.update(cx, |app, cx| {
                    app.drain_pending_font_delta(cx);
                    (
                        std::sync::Arc::clone(&app.session_writer),
                        app.collect_due_autosave_jobs(cx),
                    )
                });
                let Ok((writer, jobs)) = batch else {
                    break;
                };
                if jobs.is_empty() {
                    continue;
                }
                let results = cx
                    .background_executor()
                    .spawn(async move { writer.execute_batch(jobs) })
                    .await;
                let applied = this.update(cx, |app, cx| {
                    if app.apply_autosave_results(&results) {
                        cx.notify();
                    }
                });
                if applied.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
}

pub(crate) fn build_cached_session_state(
    w: &crate::app_workspaces::WorkspaceRuntime,
    cx: &App,
) -> SessionState {
    build_session_state(
        &w.profile_name,
        &w.workspace_root,
        w.font_size,
        &w.theme_id,
        &w.home_view,
        &w.terminal_view,
        &w.review_view,
        w.shared_context.clone(),
        cx,
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "snapshots all per-workspace view entities into SessionState"
)]
pub(crate) fn build_session_state(
    profile_name: &str,
    workspace_root: &str,
    font_size: u16,
    theme_id: &str,
    home_view: &Entity<HomeView>,
    terminal_view: &Entity<TerminalView>,
    review_view: &Entity<ReviewView>,
    shared_context: Option<SavedContextState>,
    cx: &App,
) -> SessionState {
    let home = home_view.read(cx);
    SessionState {
        active_workspace: profile_name.to_string(),
        workspace_root: workspace_root.to_string(),
        layout_preset: home.layout_preset.as_str().to_string(),
        main_split_ratio: home.main_split_ratio,
        focused_pane_id: home
            .focused_pane_id
            .as_ref()
            .map(|p| p.as_str().to_string())
            .unwrap_or_default(),
        font_size: Some(font_size),
        theme: Some(theme_id.to_string()),
        panes: home.saved_panes(cx),
        terminal: Some(terminal_view.read(cx).export_saved(cx)),
        review: Some(review_view.read(cx).export_marks()),
        shared_context,
    }
}
