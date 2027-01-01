use std::path::{Path, PathBuf};

use crate::theme::ui_px as px;
use ct_core::config::save_config_guarded;
use ct_core::config_types::{AppConfig, WorkspaceProfileConfig};
use gpui::{Context, MouseButton, PathPromptOptions, Window, div, prelude::*};

use crate::app::CtTerminalApp;
use crate::nav::ActivePopover;
use crate::theme::{FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens};

#[derive(Debug, Clone)]
pub(crate) enum PendingConfigAction {
    SaveSettings,
    AddAndSwitchWorkspace(WorkspaceProfileConfig),
}

pub(crate) fn workspace_name_from_path(path: &Path, existing: &[WorkspaceProfileConfig]) -> String {
    let base = path
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Workspace");
    if !existing.iter().any(|w| w.name == base) {
        return base.to_string();
    }
    let mut suffix = 2u32;
    loop {
        let candidate = format!("{base} ({suffix})");
        if !existing.iter().any(|w| w.name == candidate) {
            return candidate;
        }
        suffix += 1;
    }
}

pub(crate) fn render_add_workspace_row(
    theme: &ThemeTokens,
    cx: &mut Context<CtTerminalApp>,
) -> impl IntoElement {
    div()
        .id("ws-add-folder")
        .mt(px(SPACE_XS))
        .px(px(SPACE_MD))
        .py(px(SPACE_SM))
        .rounded(px(RADIUS_CONTROL))
        .border_t_1()
        .border_color(theme.border_subtle)
        .cursor_pointer()
        .text_size(px(FONT_SIZE_STATUS))
        .text_color(theme.accent_cyan_bright)
        .hover(|s| s.bg(theme.bg_hover))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.prompt_add_workspace(window, cx);
            }),
        )
        .child("+ Add Workspace…")
}

impl CtTerminalApp {
    pub fn prompt_add_workspace(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active_popover = ActivePopover::None;
        cx.notify();
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Workspace Folder".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            if let Err(err) = this.update_in(cx, |app, window, cx| {
                app.add_and_switch_workspace_path(path, window, cx);
            }) {
                tracing::debug!(error = %err, "add workspace dropped");
            }
        })
        .detach();
    }

    pub(crate) fn add_and_switch_workspace_path(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !path.is_dir() {
            tracing::warn!(path = %path.display(), "selected workspace path is not a directory");
            return;
        }
        let root_path = path.to_string_lossy().to_string();
        if let Some(existing) = self
            .config
            .workspaces
            .iter()
            .find(|w| w.root_path == root_path)
            .cloned()
        {
            self.switch_workspace(existing, window, cx);
            return;
        }
        let ws = WorkspaceProfileConfig {
            name: workspace_name_from_path(&path, &self.config.workspaces),
            root_path,
        };
        let mut next_cfg = self.config.clone();
        next_cfg.workspaces.push(ws.clone());
        self.request_save_config(
            next_cfg,
            PendingConfigAction::AddAndSwitchWorkspace(ws),
            Some(window),
            cx,
        );
    }

    /// Centralized config write guard: blocks unconfirmed overwrites in recovery mode.
    pub fn request_save_config(
        &mut self,
        next: AppConfig,
        action: PendingConfigAction,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.config_recovery_error.is_some() {
            self.pending_config_overwrite = Some((next, action));
            if let Some(win) = window {
                self.modal_focus.focus(win, cx);
            }
            self.menu_view.update(cx, |m, cx| {
                m.set_status_banner(
                    true,
                    "Recovery mode active — confirm Backup & Overwrite in the dialog to write config.toml.".into(),
                    cx,
                );
            });
            cx.notify();
            return false;
        }
        match save_config_guarded(&next, false, false) {
            Ok(_) => {
                self.finish_config_save(
                    next,
                    action,
                    "Saved to config.toml and applied live.".into(),
                    window,
                    cx,
                );
                true
            }
            Err(err) => {
                let msg = format!("Save failed: {err}");
                self.menu_view
                    .update(cx, |m, cx| m.set_status_banner(true, msg, cx));
                cx.notify();
                false
            }
        }
    }

    pub fn cancel_config_overwrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.pending_config_overwrite = None;
        self.restore_active_tab_focus(window, cx);
        cx.notify();
    }

    pub fn confirm_config_overwrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((next, action)) = self.pending_config_overwrite.take() else {
            return;
        };
        match save_config_guarded(&next, true, true) {
            Ok(bak) => {
                self.config_recovery_error = None;
                let msg = match bak
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                {
                    Some(name) => format!("Backed up {name} and saved settings."),
                    None => "Saved to config.toml and applied live.".to_string(),
                };
                self.transient_notice = Some((msg.clone(), std::time::Instant::now()));
                self.finish_config_save(next, action, msg, Some(window), cx);
            }
            Err(err) => {
                let msg = format!("Overwrite failed (recovery mode kept): {err}");
                self.transient_notice = Some((msg.clone(), std::time::Instant::now()));
                self.menu_view
                    .update(cx, |m, cx| m.set_status_banner(true, msg, cx));
                self.restore_active_tab_focus(window, cx);
                cx.notify();
            }
        }
    }

    fn finish_config_save(
        &mut self,
        next: AppConfig,
        action: PendingConfigAction,
        banner: String,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let workspaces = next.workspaces.clone();
        self.apply_saved_config(next.clone(), cx);
        self.menu_view.update(cx, |m, cx| {
            m.sync_workspaces(workspaces, cx);
            m.mark_config_saved(next, banner, cx);
        });
        match action {
            PendingConfigAction::AddAndSwitchWorkspace(ws) => {
                if let Some(win) = window {
                    self.switch_workspace(ws, win, cx);
                }
            }
            PendingConfigAction::SaveSettings => {
                if let Some(win) = window {
                    self.restore_active_tab_focus(win, cx);
                }
            }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_unique_workspace_name_from_directory_path() {
        let existing = vec![WorkspaceProfileConfig {
            name: "my-app".to_string(),
            root_path: "/tmp/old/my-app".to_string(),
        }];
        assert_eq!(
            workspace_name_from_path(Path::new("/home/u/projects/demo"), &existing),
            "demo"
        );
        assert_eq!(
            workspace_name_from_path(Path::new("/home/u/projects/my-app"), &existing),
            "my-app (2)"
        );
        assert_eq!(
            workspace_name_from_path(Path::new("/"), &existing),
            "Workspace"
        );
    }
}
