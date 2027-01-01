use ct_core::config_types::{SavedContextState, SessionState};
use gpui::{App, Context, Entity};

use crate::app::CtTerminalApp;
use crate::home_view::HomeView;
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
            let in_recovery =
                self.is_workspace_in_session_recovery(&w.profile_name, &w.workspace_root);
            if in_recovery {
                continue;
            }
            let s = build_session_state(
                &w.profile_name,
                &w.workspace_root,
                w.font_size,
                &w.theme_id,
                &w.home_view,
                &w.terminal_view,
                &w.review_view,
                w.shared_context.clone(),
                cx,
            );
            if let Err(e) = ct_core::config::save_workspace_session_guarded(&s, in_recovery) {
                tracing::warn!(error = %e, "save cached failed");
            }
        }
        self.save_session_now(cx);
    }

    pub(crate) fn flush_session_if_dirty(&mut self, cx: &App) -> bool {
        let current_seq = self
            .session_dirty
            .load(std::sync::atomic::Ordering::Relaxed);
        let now = std::time::Instant::now();
        if !self.session_save_retry.should_attempt(current_seq, now) {
            return true;
        }
        self.save_session_now(cx)
    }

    pub(crate) fn retry_save_session_now(&mut self, cx: &App) {
        self.session_save_retry.reset_for_manual_retry();
        if self.save_session_now(cx) {
            self.transient_notice = Some((
                "Session saved.".to_string(),
                std::time::Instant::now() + std::time::Duration::from_secs(4),
            ));
        }
    }

    pub(crate) fn save_session_now(&mut self, cx: &App) -> bool {
        let current_seq = self
            .session_dirty
            .load(std::sync::atomic::Ordering::Relaxed);
        let in_recovery =
            self.is_workspace_in_session_recovery(&self.profile_name, &self.workspace_root);
        if in_recovery {
            return true;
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
        match ct_core::config::save_session_with_policy(
            &session,
            in_recovery,
            self.global_session_protected,
        ) {
            Ok(()) => {
                self.session_save_retry.record_success(current_seq);
                if self.global_session_protected
                    && let Ok(true) = ct_core::config::try_recover_global_session(&session)
                {
                    self.global_session_protected = false;
                }
                true
            }
            Err(err) => {
                self.global_session_protected = true;
                let now = std::time::Instant::now();
                let next_wait = self.session_save_retry.record_failure(current_seq, now);
                let msg = match next_wait {
                    Some(wait) => format!(
                        "Session save failed (retrying in {}s): {err}",
                        wait.as_secs()
                    ),
                    None => format!(
                        "Session save paused after retries (Command Palette → Retry Save Session): {err}"
                    ),
                };
                self.transient_notice = Some((msg, now + std::time::Duration::from_secs(6)));
                tracing::warn!(error = %err, "failed to save session; protecting global session");
                false
            }
        }
    }

    pub(crate) fn terminate_cached_workspaces(&mut self, cx: &mut Context<Self>) {
        for ws in self.cached_workspaces.values() {
            ws.home_view.update(cx, |h, cx| h.terminate_all(cx));
            ws.terminal_view.update(cx, |t, cx| t.terminate_all(cx));
        }
        self.cached_workspaces.clear();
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
                let keep_going = this.update(cx, |app, cx| {
                    app.drain_pending_font_delta(cx);
                    if !app.flush_session_if_dirty(cx) {
                        cx.notify();
                    }
                });
                if keep_going.is_err() {
                    break;
                }
            }
        })
        .detach();
    }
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
