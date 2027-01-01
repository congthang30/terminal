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

    pub(crate) fn initial_recovery_workspaces(
        session_err: Option<&str>,
        name: &str,
        root: &str,
    ) -> std::collections::HashSet<String> {
        let mut set = std::collections::HashSet::new();
        if session_err.is_some() {
            set.insert(ct_core::config::workspace_session_slug(name, root));
        }
        set
    }

    pub(crate) fn startup_recovery_notice(
        config_err: Option<&str>,
        session_err: Option<&str>,
    ) -> Option<(String, std::time::Instant)> {
        config_err
            .map(|err| format!("Config error (using defaults): {err}"))
            .or_else(|| {
                session_err.map(|err| format!("Session recovery mode (autosave paused): {err}"))
            })
            .map(|msg| {
                (
                    msg,
                    std::time::Instant::now() + std::time::Duration::from_secs(6),
                )
            })
    }

    pub(crate) fn is_workspace_in_session_recovery(&self, name: &str, root: &str) -> bool {
        self.session_recovery_workspaces
            .contains(&ct_core::config::workspace_session_slug(name, root))
    }

    pub(crate) fn save_all_sessions_now(&self, cx: &App) {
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
                    app.flush_session_if_dirty(cx);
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
