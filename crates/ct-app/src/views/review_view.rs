use ct_core::config_types::{SavedReviewState, WorkspaceProfileConfig};
use ct_core::views::review::{
    ReviewFileEntry, ReviewSnapshot, build_review_summary, is_file_reviewed, load_review_snapshot,
    reconcile_review_marks, toggle_file_reviewed, toggle_hunk_reviewed,
};
use gpui::{ClipboardItem, Context, Window, prelude::*};

use crate::home_view::StateChangedCallback;
use crate::theme::ThemeTokens;
use crate::views::review_render::render_review_view;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewFilter {
    All,
    Unreviewed,
}

pub struct ReviewView {
    pub(crate) workspace_name: String,
    pub(crate) workspace_root: String,
    pub(crate) workspaces: Vec<WorkspaceProfileConfig>,
    pub(crate) snapshot: ReviewSnapshot,
    pub(crate) marks: SavedReviewState,
    pub(crate) filter: ReviewFilter,
    pub(crate) selected_path: Option<String>,
    pub(crate) is_loading: bool,
    pub(crate) error_message: Option<String>,
    pub(crate) notice: Option<String>,
    pub(crate) theme: ThemeTokens,
    on_marks_changed: Option<StateChangedCallback>,
}

impl ReviewView {
    pub fn new(
        workspace_name: String,
        workspace_root: String,
        workspaces: Vec<WorkspaceProfileConfig>,
        initial_marks: Option<SavedReviewState>,
        theme: ThemeTokens,
        on_marks_changed: Option<StateChangedCallback>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self {
            workspace_name,
            workspace_root,
            workspaces,
            snapshot: ReviewSnapshot::default(),
            marks: initial_marks.unwrap_or_default(),
            filter: ReviewFilter::All,
            selected_path: None,
            is_loading: false,
            error_message: None,
            notice: None,
            theme,
            on_marks_changed,
        };
        view.refresh(cx);
        view
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme;
        cx.notify();
    }

    pub fn set_workspaces(
        &mut self,
        workspaces: Vec<WorkspaceProfileConfig>,
        cx: &mut Context<Self>,
    ) {
        self.workspaces = workspaces;
        cx.notify();
    }

    pub fn set_workspace(
        &mut self,
        name: String,
        root: String,
        saved_marks: Option<SavedReviewState>,
        cx: &mut Context<Self>,
    ) {
        self.workspace_name = name;
        self.workspace_root = root;
        self.marks = saved_marks.unwrap_or_default();
        self.selected_path = None;
        self.notice = None;
        self.refresh(cx);
    }

    pub fn export_marks(&self) -> SavedReviewState {
        self.marks.clone()
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let root = self.workspace_root.clone();
        self.is_loading = true;
        self.error_message = None;
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { load_review_snapshot(&root) })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                v.is_loading = false;
                match res {
                    Ok(snap) => {
                        v.marks = reconcile_review_marks(&snap.files, Some(&v.marks));
                        v.snapshot = snap;
                        if v.selected_path
                            .as_deref()
                            .is_none_or(|p| !v.snapshot.files.iter().any(|f| f.path == p))
                        {
                            v.selected_path = v.snapshot.files.first().map(|f| f.path.clone());
                        }
                    }
                    Err(e) => v.error_message = Some(e.to_string()),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "review refresh dropped");
            }
        })
        .detach();
    }

    pub(crate) fn visible_files(&self) -> Vec<&ReviewFileEntry> {
        self.snapshot
            .files
            .iter()
            .filter(|f| match self.filter {
                ReviewFilter::All => true,
                ReviewFilter::Unreviewed => !is_file_reviewed(f, &self.marks),
            })
            .collect()
    }

    pub(crate) fn selected_file(&self) -> Option<&ReviewFileEntry> {
        let path = self.selected_path.as_deref()?;
        self.snapshot.files.iter().find(|f| f.path == path)
    }

    pub(crate) fn toggle_selected_file_reviewed(&mut self, cx: &mut Context<Self>) {
        if let Some(file) = self.selected_file().cloned() {
            toggle_file_reviewed(&file, &mut self.marks);
            self.notify_marks_changed();
            cx.notify();
        }
    }

    pub(crate) fn toggle_hunk(&mut self, hunk_hash: &str, cx: &mut Context<Self>) {
        if let Some(file) = self.selected_file().cloned() {
            toggle_hunk_reviewed(&file, hunk_hash, &mut self.marks);
            self.notify_marks_changed();
            cx.notify();
        }
    }

    pub(crate) fn copy_summary(&mut self, cx: &mut Context<Self>) {
        let summary = build_review_summary(&self.workspace_name, &self.snapshot, &self.marks);
        cx.write_to_clipboard(ClipboardItem::new_string(summary));
        self.notice = Some("Copied review summary to clipboard.".to_string());
        cx.notify();
    }

    fn notify_marks_changed(&self) {
        if let Some(cb) = &self.on_marks_changed {
            cb();
        }
    }
}

impl Render for ReviewView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        render_review_view(self, cx)
    }
}
