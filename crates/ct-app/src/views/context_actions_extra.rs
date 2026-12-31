use std::sync::Arc;

use ct_core::context::{
    EntryId, OperationIdentity, PublishInput, WorkspaceRegistry, capture_git_snapshot,
};
use gpui::Context;

use crate::views::context_view::{AdvancedSubPanel, ContextPanelView, ContextSubPanel};

impl ContextPanelView {
    pub fn pull_selection_into_share(&mut self, cx: &mut Context<Self>) {
        let cb = Arc::clone(&self.on_pull_selection);
        if let Some(selected) = cb(cx) {
            self.share_body_input
                .update(cx, |f, cx| f.set_value(selected, cx));
            self.sub_panel = ContextSubPanel::Advanced;
            self.advanced_tab = AdvancedSubPanel::ManualShare;
            self.status_notice = Some("Pulled selection into preview (not shared yet).".into());
        } else {
            self.error_notice = Some("No terminal selection available in focused pane.".into());
        }
        cx.notify();
    }

    pub fn submit_manual_share(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select or create a thread before sharing.".into());
            cx.notify();
            return;
        };
        let title_raw = self.share_title_input.read(cx).value().trim().to_string();
        let body = self.share_body_input.read(cx).value().trim().to_string();
        if body.is_empty() {
            self.error_notice = Some("Share body cannot be empty.".into());
            cx.notify();
            return;
        }
        let kind = self.share_kind;
        let actor = self.human_actor();
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let host = Arc::clone(&self.shared_runtime);
        let est = body.len().saturating_add(512);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, est, move |store| {
                        let op = OperationIdentity::mint_manual()?;
                        store.publish(
                            &actor,
                            &op,
                            PublishInput {
                                thread_id: tid,
                                kind,
                                body,
                                title: (!title_raw.is_empty()).then_some(title_raw),
                                summary: None,
                                tags: Vec::new(),
                                task_id: None,
                                parents: Vec::new(),
                                supersedes: None,
                                details: None,
                                source_turn: None,
                                audience_principals: None,
                                verification_status: None,
                                allow_duplicate_intent: false,
                            },
                        )
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch {
                    return;
                }
                match res {
                    Ok(rec) => {
                        v.share_title_input.update(cx, |f, cx| f.clear(cx));
                        v.share_body_input.update(cx, |f, cx| f.clear(cx));
                        v.sub_panel = ContextSubPanel::Advanced;
                        v.advanced_tab = AdvancedSubPanel::Documents;
                        v.status_notice = Some(format!(
                            "Shared {}@v{} at rev {}",
                            rec.entry_ref.id.as_str(),
                            rec.entry_ref.version,
                            rec.committed_revision
                        ));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "manual share callback dropped");
            }
        })
        .detach();
    }

    pub fn confirm_delete_selected_entry(&mut self, entry_id: EntryId, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let actor = self.human_actor();
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 256, move |store| {
                        store.delete_entry(&actor, &tid, &entry_id)
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch {
                    return;
                }
                match res {
                    Ok(rev) => {
                        v.selected_entry = None;
                        v.series_history.clear();
                        v.pending_delete_id = None;
                        v.status_notice = Some(format!("Entry tombstoned at rev {rev}."));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "delete callback dropped");
            }
        })
        .detach();
    }

    pub fn export_selected_thread_markdown(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let actor = self.human_actor();
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let reg = WorkspaceRegistry::default_location().map_err(|e| e.to_string())?;
                    let dest = reg
                        .base_dir()
                        .join("exports")
                        .join(format!("{}.md", tid.as_str()));
                    let dest_c = dest.clone();
                    let out = host
                        .run_on_workspace(&ws_id, &path, 1024, move |store| {
                            store.export_thread_markdown(&actor, &tid, &dest_c)
                        })
                        .map_err(|e| e.to_string())?;
                    Ok::<(String, usize, i64, bool), String>((
                        dest.to_string_lossy().into_owned(),
                        out.entry_count,
                        out.workspace_revision,
                        out.is_truncated,
                    ))
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch {
                    return;
                }
                match res {
                    Ok((dest, count, rev, trunc)) => {
                        let suffix = if trunc { " (truncated)" } else { "" };
                        v.status_notice = Some(format!(
                            "Exported {count} entries (rev {rev}){suffix} -> {dest}"
                        ));
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "export callback dropped");
            }
        })
        .detach();
    }

    pub fn capture_git_evidence_snapshot(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread before capturing snapshot.".into());
            cx.notify();
            return;
        };
        let root = std::path::PathBuf::from(self.workspace_root.clone());
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let now_ms = ct_core::context::ContextClock::System.now_ms();
                    let snap =
                        capture_git_snapshot(&root, now_ms, None).map_err(|e| e.to_string())?;
                    let sid = snap.snapshot_id.clone();
                    let count = snap.files.len();
                    let inc = snap.is_incomplete;
                    let rev = host
                        .run_on_workspace(&ws_id, &path, 2048, move |store| {
                            store.record_snapshot(&tid, &snap)
                        })
                        .map_err(|e| e.to_string())?;
                    Ok::<(String, usize, i64, bool), String>((sid, count, rev, inc))
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch || v.thread_epoch != t_epoch {
                    return;
                }
                match res {
                    Ok((sid, count, rev, incomplete)) => {
                        let flag = if incomplete { " (incomplete)" } else { "" };
                        v.status_notice = Some(format!(
                            "Captured Git snapshot {sid}: {count} files at rev {rev}{flag}"
                        ));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "snapshot callback dropped");
            }
        })
        .detach();
    }
}
