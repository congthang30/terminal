use ct_core::context::{ContextLevel, EntryRef, EntryVersionSummary, ReadInput, ReadOutput};
use gpui::Context;

use crate::views::context_view::ContextPanelView;

impl ContextPanelView {
    pub fn load_thread_summary_async(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread to build L1 summary.".into());
            cx.notify();
            return;
        };
        let actor = self.human_actor();
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let store = Self::open_existing_store(&ws_id, &path)?;
                    let sum = store
                        .generate_thread_summary(&actor, &tid)
                        .map_err(|e| e.to_string())?;
                    let (text, truncated) =
                        sum.render_plain_text(ContextLevel::L1ThreadSummary.max_utf8_bytes());
                    Ok::<(String, i64, bool), String>((text, sum.through_revision, truncated))
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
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
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    store.rebuild_search_index().map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(count) => {
                        v.status_notice = Some(format!(
                            "Rebuilt FTS5 search index ({count} effective entries)."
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

    pub fn load_entry_preview_async(&mut self, entry_ref: EntryRef, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        self.generation = self.generation.wrapping_add(1);
        let gen_id = self.generation;
        let actor = self.human_actor();
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    let read = store
                        .read_historical(
                            &actor,
                            ReadInput {
                                thread_id: tid.clone(),
                                entry_ref: entry_ref.clone(),
                                bytes: Some(8192),
                                cursor: None,
                            },
                        )
                        .map_err(|e| e.to_string())?;
                    let hist = store
                        .list_series_history(&actor, &tid, &entry_ref.id)
                        .map_err(|e| e.to_string())?;
                    Ok::<(ReadOutput, Vec<EntryVersionSummary>), String>((read, hist))
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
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
}
