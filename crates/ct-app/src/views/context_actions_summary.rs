use std::sync::Arc;

use ct_core::context::{ContextLevel, EntryRef, EntryVersionSummary, ReadInput, ReadOutput};
use gpui::Context;

use crate::views::context_state::should_apply_thread_callback;
use crate::views::context_view::{ContextPanelView, ContextTogglePhase};

impl ContextPanelView {
    pub fn load_thread_summary_async(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread to build L1 summary.".into());
            cx.notify();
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
                    host.run_on_workspace(&ws_id, &path, 1024, move |store| {
                        let sum = store.generate_thread_summary(&actor, &tid)?;
                        let (text, truncated) =
                            sum.render_plain_text(ContextLevel::L1ThreadSummary.max_utf8_bytes());
                        Ok((text, sum.through_revision, truncated))
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if !should_apply_thread_callback(v.workspace_epoch, epoch, v.thread_epoch, t_epoch)
                {
                    return;
                }
                match res {
                    Ok((text, rev, trunc)) => {
                        v.selected_entry = None;
                        v.thread_summary_text = Some(text);
                        let suffix = if trunc {
                            " (truncated to L1 budget)"
                        } else {
                            ""
                        };
                        v.status_notice =
                            Some(format!("Generated L1 summary through rev {rev}{suffix}."));
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "summary callback dropped");
            }
        })
        .detach();
    }

    pub fn rebuild_search_index_async(&mut self, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 1024, |store| store.rebuild_search_index())
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(count) => {
                        v.status_notice = Some(format!(
                            "Rebuilt Entry FTS5 search index ({count} effective entries)."
                        ));
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "rebuild index callback dropped");
            }
        })
        .detach();
    }

    pub fn set_delivery_budget(
        &mut self,
        preset: ct_core::shared_runtime::TokenBudgetPreset,
        cx: &mut Context<Self>,
    ) {
        self.runtime_state.budget_preset = preset;
        self.notify_saved_state(cx);
        self.status_notice = Some(format!(
            "Default delivery & preview budget set to '{}' (applies to new agent sessions).",
            preset.to_label()
        ));
        cx.notify();
    }

    pub fn rebuild_conversation_index_async(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 1024, |store| {
                        store.rebuild_conversation_search_index()
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(count) => {
                        v.status_notice = Some(format!(
                            "Rebuilt conversation FTS5 index ({count} messages indexed)."
                        ));
                        v.refresh_runtime_panel_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "rebuild conversation index callback dropped");
            }
        })
        .detach();
    }

    pub fn load_entry_preview_async(&mut self, entry_ref: EntryRef, cx: &mut Context<Self>) {
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        self.preview_seq = self.preview_seq.wrapping_add(1);
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let pseq = self.preview_seq;
        let actor = self.human_actor();
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 2048, move |store| {
                            let read = store.read_historical(
                                &actor,
                                ReadInput {
                                    thread_id: tid.clone(),
                                    entry_ref: entry_ref.clone(),
                                    bytes: Some(8192),
                                    cursor: None,
                                },
                            )?;
                            let hist = store.list_series_history(&actor, &tid, &entry_ref.id)?;
                            Ok::<
                                (ReadOutput, Vec<EntryVersionSummary>),
                                ct_core::context::ContextError,
                            >((read, hist))
                        })
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if !should_apply_thread_callback(v.workspace_epoch, epoch, v.thread_epoch, t_epoch)
                    || v.preview_seq != pseq
                {
                    return;
                }
                match res {
                    Ok((read, hist)) => {
                        v.selected_entry = Some(read);
                        v.series_history = hist;
                        v.pending_delete_id = None;
                        v.error_notice = None;
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "preview load dropped");
            }
        })
        .detach();
    }

    pub fn load_more_preview_async(&mut self, cx: &mut Context<Self>) {
        const MAX_PREVIEW_BYTES: usize = 128 * 1024;
        if self.toggle_phase != ContextTogglePhase::Enabled {
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let Some(sel) = self.selected_entry.as_mut() else {
            return;
        };
        if sel.body.len() >= MAX_PREVIEW_BYTES {
            self.status_notice = Some("Preview memory limit (128 KiB) reached.".into());
            cx.notify();
            return;
        }
        let Some(cursor) = sel.next.take() else {
            return;
        };
        let entry_ref = sel.meta.entry_ref.clone();
        let epoch = self.workspace_epoch;
        let t_epoch = self.thread_epoch;
        let pseq = self.preview_seq;
        let actor = self.human_actor();
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 4096, move |store| {
                        store.read_historical(
                            &actor,
                            ReadInput {
                                thread_id: tid,
                                entry_ref,
                                bytes: Some(8192),
                                cursor: Some(cursor),
                            },
                        )
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if !should_apply_thread_callback(v.workspace_epoch, epoch, v.thread_epoch, t_epoch)
                    || v.preview_seq != pseq
                {
                    return;
                }
                match res {
                    Ok(page) => {
                        if let Some(cur) = v.selected_entry.as_mut()
                            && cur.meta.entry_ref == page.meta.entry_ref
                        {
                            cur.body.push_str(&page.body);
                            cur.truncated = page.truncated || cur.body.len() >= MAX_PREVIEW_BYTES;
                            cur.next = if cur.body.len() >= MAX_PREVIEW_BYTES {
                                None
                            } else {
                                page.next
                            };
                            v.error_notice = None;
                        }
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "load more preview dropped");
            }
        })
        .detach();
        cx.notify();
    }
}
