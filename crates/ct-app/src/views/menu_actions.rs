use std::path::Path;
use std::sync::Arc;

use ct_core::config::{save_config, validate_config};
use ct_core::config_types::{PaneTemplateConfig, ShortcutsConfig, WorkspaceProfileConfig};
use ct_core::shortcuts::{set_shortcut_by_key, shortcut_entries};
use gpui::{Context, PathPromptOptions};

use crate::views::menu_view::MenuView;
use crate::workspace_picker::workspace_name_from_path;

impl MenuView {
    pub(crate) fn collect_shortcuts_from_inputs(&self, cx: &gpui::App) -> ShortcutsConfig {
        let mut out = self.draft.shortcuts.clone();
        for (key, field) in &self.shortcut_fields {
            set_shortcut_by_key(&mut out, key, field.read(cx).value().trim().to_string());
        }
        out
    }

    pub(crate) fn reset_shortcuts_to_default(&mut self, cx: &mut Context<Self>) {
        let defaults = ShortcutsConfig::default();
        self.draft.shortcuts = defaults.clone();
        for (entry, (_, field)) in shortcut_entries(&defaults)
            .into_iter()
            .zip(self.shortcut_fields.iter())
        {
            field.update(cx, |f, cx| f.set_value(entry.value, cx));
        }
        self.status_banner = Some((false, "Shortcuts reset to defaults (click Save).".into()));
        cx.notify();
    }

    pub(crate) fn browse_workspace_root(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Select Workspace Folder".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            if let Err(err) = this.update(cx, |view, cx| {
                let root = path.to_string_lossy().to_string();
                view.new_ws_root.update(cx, |f, cx| f.set_value(root, cx));
                if view.new_ws_name.read(cx).value().trim().is_empty() {
                    let name = workspace_name_from_path(&path, &view.draft.workspaces);
                    view.new_ws_name.update(cx, |f, cx| f.set_value(name, cx));
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "browse workspace root dropped");
            }
        })
        .detach();
    }

    pub fn sync_workspaces(
        &mut self,
        workspaces: Vec<WorkspaceProfileConfig>,
        cx: &mut Context<Self>,
    ) {
        self.saved_config.workspaces = workspaces.clone();
        self.draft.workspaces = workspaces;
        cx.notify();
    }

    pub(crate) fn add_workspace_from_inputs(&mut self, cx: &mut Context<Self>) {
        let name = self.new_ws_name.read(cx).value().trim().to_string();
        let root = self.new_ws_root.read(cx).value().trim().to_string();
        if name.is_empty() || root.is_empty() {
            self.status_banner = Some((true, "Workspace name and root path are required.".into()));
            cx.notify();
            return;
        }
        if !Path::new(&root).is_dir() {
            self.status_banner = Some((true, format!("Directory not found: {root}")));
            cx.notify();
            return;
        }
        self.draft.workspaces.push(WorkspaceProfileConfig {
            name,
            root_path: root,
        });
        self.new_ws_name.update(cx, |f, cx| f.clear(cx));
        self.new_ws_root.update(cx, |f, cx| f.clear(cx));
        self.status_banner = Some((false, "Workspace added (click Save Settings).".into()));
        cx.notify();
    }

    pub(crate) fn set_default_workspace(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(ws) = self.draft.workspaces.get(idx).cloned() {
            self.draft.profile_name = ws.name.clone();
            self.draft.workspace_root = ws.root_path;
            self.profile_input
                .update(cx, |f, cx| f.set_value(ws.name, cx));
            cx.notify();
        }
    }

    pub(crate) fn remove_workspace(&mut self, idx: usize, cx: &mut Context<Self>) {
        if self.draft.workspaces.len() <= 1 || idx >= self.draft.workspaces.len() {
            return;
        }
        self.draft.workspaces.remove(idx);
        cx.notify();
    }

    pub(crate) fn add_default_pane_from_inputs(&mut self, cx: &mut Context<Self>) {
        let title = self.new_pane_title.read(cx).value().trim().to_string();
        let cmd_raw = self.new_pane_cmd.read(cx).value().trim().to_string();
        self.draft.default_panes.push(PaneTemplateConfig {
            title,
            icon: "terminal".to_string(),
            watermark: "none".to_string(),
            cwd: None,
            startup_cmd: (!cmd_raw.is_empty()).then_some(cmd_raw),
            ratio: 25.0,
        });
        self.new_pane_title.update(cx, |f, cx| f.clear(cx));
        self.new_pane_cmd.update(cx, |f, cx| f.clear(cx));
        cx.notify();
    }

    pub(crate) fn remove_default_pane(&mut self, idx: usize, cx: &mut Context<Self>) {
        if self.draft.default_panes.len() <= 1 || idx >= self.draft.default_panes.len() {
            return;
        }
        self.draft.default_panes.remove(idx);
        cx.notify();
    }

    pub(crate) fn save_draft(&mut self, cx: &mut Context<Self>) {
        self.draft.profile_name = self.profile_input.read(cx).value().trim().to_string();
        self.draft.app_title = self.title_input.read(cx).value().trim().to_string();
        let avatar_raw = self.avatar_input.read(cx).value().trim().to_string();
        self.draft.avatar_path = (!avatar_raw.is_empty()).then_some(avatar_raw);
        self.draft.shortcuts = self.collect_shortcuts_from_inputs(cx);
        self.draft.theme = self.active_theme_id.clone();

        if let Err(err) = validate_config(&self.draft) {
            self.status_banner = Some((true, err.to_string()));
            cx.notify();
            return;
        }
        if let Err(err) = save_config(&self.draft) {
            self.status_banner = Some((true, format!("Save failed: {err}")));
            cx.notify();
            return;
        }
        let needs_restart = self.draft.force_dom_renderer != self.saved_config.force_dom_renderer
            || self.draft.default_panes != self.saved_config.default_panes;
        self.saved_config = self.draft.clone();
        let cb = Arc::clone(&self.on_save_config);
        cb(self.draft.clone(), cx);
        self.status_banner = Some((
            false,
            if needs_restart {
                "Saved to config.toml (restart / new session required for panes & renderer).".into()
            } else {
                "Saved to config.toml and applied live.".into()
            },
        ));
        cx.notify();
    }

    pub(crate) fn revert_draft(&mut self, cx: &mut Context<Self>) {
        let saved = self.saved_config.clone();
        self.draft = saved.clone();
        self.profile_input
            .update(cx, |f, cx| f.set_value(saved.profile_name, cx));
        self.title_input
            .update(cx, |f, cx| f.set_value(saved.app_title, cx));
        self.avatar_input.update(cx, |f, cx| {
            f.set_value(saved.avatar_path.unwrap_or_default(), cx)
        });
        for (entry, (_, field)) in shortcut_entries(&saved.shortcuts)
            .into_iter()
            .zip(self.shortcut_fields.iter())
        {
            field.update(cx, |f, cx| f.set_value(entry.value, cx));
        }
        self.status_banner = Some((false, "Reverted unsaved changes.".into()));
        cx.notify();
    }
}
