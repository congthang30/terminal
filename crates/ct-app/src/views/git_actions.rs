use ct_core::views::git::{
    checkout_branch, commit_staged, load_commit_diff, load_file_diff, run_sync, stage_toggle,
};
use ct_core::views::git_parse::{GitCommitItem, GitFileChange};
use gpui::Context;

use crate::views::git_view::{GitView, SelectedGitTarget};

impl GitView {
    pub(crate) fn select_file(&mut self, item: GitFileChange, cx: &mut Context<Self>) {
        self.selected = Some(SelectedGitTarget::File {
            path: item.path.clone(),
            is_staged: item.is_staged,
        });
        self.diff_title = format!(
            "{}{}",
            if item.is_staged { "[Staged] " } else { "" },
            item.path
        );
        let root = self.workspace_root.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    load_file_diff(&root, &item.path, item.is_staged, item.is_untracked)
                })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(diff) => {
                    view.diff_text = diff;
                    cx.notify();
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "git file diff update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn select_commit(&mut self, item: GitCommitItem, cx: &mut Context<Self>) {
        self.selected = Some(SelectedGitTarget::Commit {
            hash: item.hash.clone(),
        });
        self.diff_title = format!("{} · {}", item.short_hash, item.subject);
        let root = self.workspace_root.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { load_commit_diff(&root, &item.hash) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(diff) => {
                    view.diff_text = diff;
                    cx.notify();
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "git commit diff update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn toggle_stage(
        &mut self,
        path: String,
        should_stage: bool,
        cx: &mut Context<Self>,
    ) {
        let root = self.workspace_root.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { stage_toggle(&root, &path, should_stage).map(|()| path) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(p) => {
                    view.status_note =
                        format!("{} {p}", if should_stage { "Staged" } else { "Unstaged" });
                    view.refresh(cx);
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "git stage update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn do_commit(&mut self, cx: &mut Context<Self>) {
        let msg = self.commit_input.read(cx).value().trim().to_string();
        if msg.is_empty() {
            self.status_note = "Commit message cannot be empty".to_string();
            cx.notify();
            return;
        }
        let root = self.workspace_root.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { commit_staged(&root, &msg) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(summary) => {
                    view.commit_input.update(cx, |inp, cx| inp.clear(cx));
                    view.status_note = summary;
                    view.refresh(cx);
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "git commit update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn do_checkout(&mut self, branch: String, cx: &mut Context<Self>) {
        let root = self.workspace_root.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { checkout_branch(&root, &branch).map(|()| branch) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(name) => {
                    view.status_note = format!("Switched to {name}");
                    view.refresh(cx);
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "git checkout update dropped");
            }
        })
        .detach();
    }

    pub(crate) fn do_sync(&mut self, action: &'static str, cx: &mut Context<Self>) {
        self.status_note = format!("git {action}…");
        cx.notify();
        let root = self.workspace_root.clone();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { run_sync(&root, action) })
                .await;
            if let Err(err) = this.update(cx, |view, cx| match res {
                Ok(msg) => {
                    view.status_note = msg;
                    view.refresh(cx);
                }
                Err(err) => {
                    view.status_note = err.to_string();
                    cx.notify();
                }
            }) {
                tracing::debug!(error = %err, "git sync update dropped");
            }
        })
        .detach();
    }
}
