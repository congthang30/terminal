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
        if let Some((failures, retry_after)) = self.session_save_retry
            && (failures > MAX_AUTO_SAVE_RETRIES || std::time::Instant::now() < retry_after)
        {
            return true;
        }
        let is_dirty = self
            .session_dirty
            .lock()
            .map(|mut guard| std::mem::replace(&mut *guard, false))
            .unwrap_or(false);
        if !is_dirty {
            return true;
        }
        if self.save_session_now(cx) {
            return true;
        }
        let failures = self
            .session_save_retry
            .map_or(1, |(f, _)| f.saturating_add(1));
        let retry_at = next_retry_backoff(failures)
            .map(|d| std::time::Instant::now() + d)
            .unwrap_or_else(std::time::Instant::now);
        self.session_save_retry = Some((failures, retry_at));
        false
    }

    pub(crate) fn save_session_now(&mut self, cx: &App) -> bool {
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
                self.session_save_retry = None;
                if self.global_session_protected
                    && let Ok(true) = ct_core::config::try_recover_global_session(&session)
                {
                    self.global_session_protected = false;
                }
                true
            }
            Err(err) => {
                self.global_session_protected = true;
                self.mark_session_dirty();
                self.transient_notice = Some((
                    format!("Session save failed (retrying): {err}"),
                    std::time::Instant::now() + std::time::Duration::from_secs(6),
                ));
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

pub(crate) const MAX_AUTO_SAVE_RETRIES: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CachedRecoveryDecision {
    KeepCachedHealthy,
    ReloadRepairedFromDisk,
    KeepCachedProtected,
}

pub(crate) fn decide_cached_recovery(
    in_recovery: bool,
    disk_repaired: bool,
    cached_busy_panes: usize,
) -> CachedRecoveryDecision {
    if !in_recovery {
        CachedRecoveryDecision::KeepCachedHealthy
    } else if disk_repaired && cached_busy_panes == 0 {
        CachedRecoveryDecision::ReloadRepairedFromDisk
    } else {
        CachedRecoveryDecision::KeepCachedProtected
    }
}

pub(crate) fn next_retry_backoff(failures: u8) -> Option<std::time::Duration> {
    if failures == 0 || failures > MAX_AUTO_SAVE_RETRIES {
        None
    } else {
        Some(std::time::Duration::from_secs(1u64 << (failures - 1)))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_recovery_decision_never_overwrites_repaired_disk_session() {
        assert_eq!(
            decide_cached_recovery(false, true, 0),
            CachedRecoveryDecision::KeepCachedHealthy
        );
        assert_eq!(
            decide_cached_recovery(true, true, 0),
            CachedRecoveryDecision::ReloadRepairedFromDisk
        );
        assert_eq!(
            decide_cached_recovery(true, true, 1),
            CachedRecoveryDecision::KeepCachedProtected
        );
        assert_eq!(
            decide_cached_recovery(true, false, 0),
            CachedRecoveryDecision::KeepCachedProtected
        );
    }

    #[test]
    fn next_retry_backoff_is_bounded() {
        let secs: Vec<Option<u64>> = (0..=6)
            .map(|n| next_retry_backoff(n).map(|d| d.as_secs()))
            .collect();
        assert_eq!(
            secs,
            vec![None, Some(1), Some(2), Some(4), Some(8), Some(16), None]
        );
    }
}
