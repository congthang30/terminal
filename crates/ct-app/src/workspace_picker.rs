use std::path::{Path, PathBuf};

use crate::theme::ui_px as px;
use ct_core::config::save_config;
use ct_core::config_types::WorkspaceProfileConfig;
use gpui::{Context, MouseButton, PathPromptOptions, Window, div, prelude::*};

use crate::app::CtTerminalApp;
use crate::nav::ActivePopover;
use crate::theme::{FONT_SIZE_STATUS, RADIUS_CONTROL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens};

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
        self.config.workspaces.push(ws.clone());
        if let Err(err) = save_config(&self.config) {
            tracing::warn!(error = %err, "failed to save config after adding workspace");
        }
        let next_list = self.config.workspaces.clone();
        self.menu_view
            .update(cx, |m, cx| m.sync_workspaces(next_list.clone(), cx));
        self.review_view
            .update(cx, |r, cx| r.set_workspaces(next_list, cx));
        self.switch_workspace(ws, window, cx);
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
