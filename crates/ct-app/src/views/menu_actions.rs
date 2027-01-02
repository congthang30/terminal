use std::path::Path;
use std::sync::Arc;

use ct_core::config::validate_config;
use ct_core::config_types::{ShortcutsConfig, WorkspaceProfileConfig};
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
        merge_external_workspaces(&self.saved_config.workspaces, &mut self.draft, &workspaces);
        self.saved_config.workspaces = workspaces;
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
            self.draft.profile_name = ws.name;
            self.draft.workspace_root = ws.root_path;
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

    pub(crate) fn save_draft(&mut self, cx: &mut Context<Self>) {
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
        let cb = Arc::clone(&self.on_save_config);
        cb(self.draft.clone(), cx);
    }

    pub(crate) fn revert_draft(&mut self, cx: &mut Context<Self>) {
        let saved = self.saved_config.clone();
        self.draft = saved.clone();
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

pub(crate) fn merge_external_workspaces(
    prev_saved: &[WorkspaceProfileConfig],
    draft: &mut ct_core::config_types::AppConfig,
    next_saved: &[WorkspaceProfileConfig],
) {
    for ws in next_saved {
        let is_new = !prev_saved.iter().any(|p| p.root_path == ws.root_path);
        if !is_new {
            continue;
        }
        if let Some(existing) = draft
            .workspaces
            .iter_mut()
            .find(|d| d.root_path == ws.root_path)
        {
            // WHY: align name (and default profile_name if pointing to this path) with the
            // already-persisted workspace so workspace_session_slug never splits into two sessions.
            existing.name = ws.name.clone();
            if draft.workspace_root == ws.root_path {
                draft.profile_name = ws.name.clone();
            }
        } else {
            draft.workspaces.push(ws.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ct_core::config::workspace_session_slug;
    use ct_core::config_types::{AppConfig, SessionState};

    fn ws(name: &str, root: &str) -> WorkspaceProfileConfig {
        WorkspaceProfileConfig {
            name: name.to_string(),
            root_path: root.to_string(),
        }
    }

    #[test]
    fn merge_external_workspaces_preserves_unsaved_draft_edits_and_deletions() {
        let prev_saved = vec![ws("A", "/a"), ws("B", "/b")];
        let mut draft = AppConfig {
            profile_name: "Draft".to_string(),
            workspace_root: "/draft".to_string(),
            workspaces: vec![ws("A", "/a"), ws("Draft", "/draft")],
            ..AppConfig::default()
        };
        let next_saved = vec![ws("A", "/a"), ws("B", "/b"), ws("C", "/c")];
        merge_external_workspaces(&prev_saved, &mut draft, &next_saved);
        assert_eq!(
            draft.workspaces,
            vec![ws("A", "/a"), ws("Draft", "/draft"), ws("C", "/c")]
        );

        // Same root_path added externally aligns both draft workspace entry AND default
        // profile_name so SessionState::from_config resolves the exact same session slug.
        let next_same_path = vec![
            ws("A", "/a"),
            ws("B", "/b"),
            ws("C", "/c"),
            ws("persisted-draft", "/draft"),
        ];
        merge_external_workspaces(&next_saved, &mut draft, &next_same_path);
        assert_eq!(
            draft.workspaces,
            vec![
                ws("A", "/a"),
                ws("persisted-draft", "/draft"),
                ws("C", "/c")
            ]
        );
        assert_eq!(draft.profile_name, "persisted-draft");
        let sess = SessionState::from_config(&draft);
        assert_eq!(
            workspace_session_slug(&sess.active_workspace, &sess.workspace_root),
            workspace_session_slug("persisted-draft", "/draft")
        );
    }
}
