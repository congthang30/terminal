use crate::theme::ui_px as px;
use ct_core::views::git::{GitOverview, load_overview};
use gpui::{Context, Entity, FontWeight, Window, div, prelude::*};

use crate::theme::{
    FONT_SIZE_SMALL, FONT_SIZE_STATUS, RADIUS_PANEL, SPACE_MD, SPACE_SM, SPACE_XS, ThemeTokens,
};
use crate::views::git_diff::render_colorized_diff;
use crate::views::git_sidebar::{git_small_btn, render_git_sidebar};
use crate::views::text_field::InlineTextField;

#[derive(Clone, PartialEq, Eq)]
pub(crate) enum SelectedGitTarget {
    File { path: String, is_staged: bool },
    Commit { hash: String },
}

pub struct GitView {
    pub(crate) workspace_root: String,
    overview: Option<GitOverview>,
    pub(crate) selected: Option<SelectedGitTarget>,
    pub(crate) diff_title: String,
    pub(crate) diff_text: String,
    pub(crate) status_note: String,
    pub(crate) commit_input: Entity<InlineTextField>,
    pub(crate) theme: ThemeTokens,
}

impl GitView {
    pub fn new(workspace_root: String, theme: ThemeTokens, cx: &mut Context<Self>) -> Self {
        let commit_input = cx.new(|cx| {
            InlineTextField::new(
                "git-commit-input",
                "Commit message…",
                theme.clone(),
                None,
                None,
                cx,
            )
        });
        let mut view = Self {
            workspace_root,
            overview: None,
            selected: None,
            diff_title: "Select a changed file or commit to inspect diff".to_string(),
            diff_text: String::new(),
            status_note: String::new(),
            commit_input,
            theme,
        };
        view.refresh(cx);
        view
    }

    pub fn set_workspace_root(&mut self, next_root: String, cx: &mut Context<Self>) {
        self.workspace_root = next_root;
        self.selected = None;
        self.diff_text.clear();
        self.refresh(cx);
    }

    pub fn set_theme(&mut self, theme: ThemeTokens, cx: &mut Context<Self>) {
        self.theme = theme.clone();
        self.commit_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let root = self.workspace_root.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { load_overview(&root) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(ov) => {
                    let first_file = ov.unstaged.first().or_else(|| ov.staged.first()).cloned();
                    let first_commit = ov.commits.first().cloned();
                    view.overview = Some(ov);
                    if view.selected.is_none() {
                        if let Some(f) = first_file {
                            view.select_file(f, cx);
                        } else if let Some(c) = first_commit {
                            view.select_commit(c, cx);
                        }
                    }
                    cx.notify();
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "git overview update dropped");
            }
        })
        .detach();
    }
}

impl Render for GitView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let (branch_label, ab_label) = match &self.overview {
            Some(ov) if ov.is_repo => {
                let up = ov
                    .upstream
                    .as_deref()
                    .map_or(String::new(), |u| format!("{u} "));
                (
                    format!("⎇ {}", ov.branch),
                    format!("{up}↑{} ↓{}", ov.ahead, ov.behind),
                )
            }
            _ => ("Not a git repo".to_string(), "—".to_string()),
        };

        let toolbar = div()
            .flex()
            .items_center()
            .justify_between()
            .px(px(SPACE_MD))
            .py(px(SPACE_SM))
            .border_b_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_pane_header)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_MD))
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_STATUS))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.accent_cyan)
                            .child(branch_label),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_muted)
                            .child(ab_label),
                    )
                    .child(
                        div()
                            .text_size(px(FONT_SIZE_SMALL))
                            .text_color(theme.text_dim)
                            .child(self.status_note.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SPACE_XS))
                    .child(git_small_btn(
                        "git-fetch".into(),
                        "Fetch",
                        theme,
                        cx.listener(|t, _, _, cx| t.do_sync("fetch", cx)),
                    ))
                    .child(git_small_btn(
                        "git-pull".into(),
                        "Pull",
                        theme,
                        cx.listener(|t, _, _, cx| t.do_sync("pull", cx)),
                    ))
                    .child(git_small_btn(
                        "git-push".into(),
                        "Push",
                        theme,
                        cx.listener(|t, _, _, cx| t.do_sync("push", cx)),
                    ))
                    .child(git_small_btn(
                        "git-refresh".into(),
                        "Refresh",
                        theme,
                        cx.listener(|t, _, _, cx| t.refresh(cx)),
                    )),
            );

        let diff_pane = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .h_full()
            .child(
                div()
                    .px(px(SPACE_MD))
                    .py(px(SPACE_SM))
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .bg(theme.bg_pane_header)
                    .text_size(px(FONT_SIZE_STATUS))
                    .text_color(theme.text_primary)
                    .child(self.diff_title.clone()),
            )
            .child(render_colorized_diff(&self.diff_text, theme));

        div()
            .flex()
            .flex_col()
            .flex_1()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS_PANEL))
            .border_1()
            .border_color(theme.border_unfocused)
            .bg(theme.bg_window)
            .overflow_hidden()
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(render_git_sidebar(self, self.overview.as_ref(), cx))
                    .child(diff_pane),
            )
    }
}
