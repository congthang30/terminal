use std::path::PathBuf;

use ct_core::context::{
    AgentTask, EntryMeta, GrantBinding, ProviderId, SearchInput, ThreadId, ThreadRecord,
    WorkspaceId,
};
use gpui::Context;

use crate::views::context_view::ContextPanelView;

pub(crate) struct WorkspaceContextSnapshot {
    pub workspace_id: WorkspaceId,
    pub db_path: PathBuf,
    pub revision: i64,
    pub threads: Vec<ThreadRecord>,
    pub selected_thread: Option<ThreadId>,
    pub entries: Vec<EntryMeta>,
    pub grants: Vec<GrantBinding>,
    pub tasks: Vec<AgentTask>,
}

impl ContextPanelView {
    pub fn toggle_enabled(&mut self, cx: &mut Context<Self>) {
        let next = !self.is_enabled;
        self.is_enabled = next;
        self.generation = self.generation.wrapping_add(1);
        self.error_notice = None;
        self.notify_saved_state(cx);
        let name = self.workspace_name.clone();
        let root = self.workspace_root.clone();
        if !next {
            self.threads.clear();
            self.entries.clear();
            self.selected_entry = None;
            self.thread_summary_text = None;
            self.series_history.clear();
            self.pending_delete_id = None;
            self.grants.clear();
            self.tasks.clear();
            self.workspace_id = None;
            self.db_path = None;
            self.current_revision = 0;
            self.status_notice = Some("Shared Context disabled; active grants revoked.".into());
            cx.background_executor()
                .spawn(async move {
                    if let Ok((_ws, _p, mut store)) = Self::open_store_for_workspace(&name, &root)
                        && let Err(err) = store.set_workspace_enabled(false)
                    {
                        tracing::warn!(error = %err, "disable shared context failed");
                    }
                })
                .detach();
            cx.notify();
            return;
        }
        let gen_id = self.generation;
        self.status_notice = Some("Enabling workspace Shared Context...".into());
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let (_ws, _p, mut store) = Self::open_store_for_workspace(&name, &root)?;
                    store.set_workspace_enabled(true).map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id || !v.is_enabled {
                    return;
                }
                match res {
                    Ok(_) => v.refresh_workspace_async(cx),
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "enable shared context callback dropped");
            }
        })
        .detach();
        cx.notify();
    }

    pub fn refresh_workspace_async(&mut self, cx: &mut Context<Self>) {
        if !self.is_enabled {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.is_loading = true;
        let gen_id = self.generation;
        let name = self.workspace_name.clone();
        let root = self.workspace_root.clone();
        let show_archived = self.show_archived;
        let preferred_thread = self.selected_thread_id.clone();
        let kind_filter = self.kind_filter;
        let provider_filter = self
            .provider_filter
            .as_deref()
            .and_then(|p| ProviderId::parse(p).ok());
        let query = self.search_input.read(cx).value().trim().to_string();
        let actor = self.human_actor();

        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let (ws_id, db_path, store) = Self::open_store_for_workspace(&name, &root)?;
                    let threads = store
                        .list_threads(show_archived)
                        .map_err(|e| e.to_string())?;
                    let selected_thread = preferred_thread
                        .filter(|tid| threads.iter().any(|t| &t.id == tid))
                        .or_else(|| threads.first().map(|t| t.id.clone()));
                    let entries = if let Some(ref tid) = selected_thread {
                        store
                            .search(
                                &actor,
                                tid,
                                SearchInput {
                                    kind: kind_filter,
                                    provider: provider_filter,
                                    query: (!query.is_empty()).then_some(query),
                                    limit: Some(20),
                                    ..SearchInput::default()
                                },
                            )
                            .map(|out| out.items)
                            .map_err(|e| e.to_string())?
                    } else {
                        Vec::new()
                    };
                    let grants = store.list_active_grants().map_err(|e| e.to_string())?;
                    let tasks = if let Some(ref tid) = selected_thread {
                        store.list_tasks(tid).map_err(|e| e.to_string())?
                    } else {
                        Vec::new()
                    };
                    let revision = store.workspace_state().map_or(0, |s| s.current_revision);
                    Ok::<WorkspaceContextSnapshot, String>(WorkspaceContextSnapshot {
                        workspace_id: ws_id,
                        db_path,
                        revision,
                        threads,
                        selected_thread,
                        entries,
                        grants,
                        tasks,
                    })
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                v.is_loading = false;
                match res {
                    Ok(snap) => {
                        v.workspace_id = Some(snap.workspace_id);
                        v.db_path = Some(snap.db_path);
                        v.current_revision = snap.revision;
                        v.threads = snap.threads;
                        v.selected_thread_id = snap.selected_thread;
                        v.entries = snap.entries;
                        v.grants = snap.grants;
                        v.tasks = snap.tasks;
                        v.error_notice = None;
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "context refresh dropped");
            }
        })
        .detach();
    }

    pub fn create_thread_from_input(&mut self, cx: &mut Context<Self>) {
        let title = self.new_thread_input.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.error_notice = Some("Enter a thread title first.".into());
            cx.notify();
            return;
        }
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let gen_id = self.generation;
        self.new_thread_input.update(cx, |f, cx| f.clear(cx));
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    store.create_thread(&title).map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(thr) => {
                        v.selected_thread_id = Some(thr.id.clone());
                        if v.default_thread_id.is_none() {
                            v.default_thread_id = Some(thr.id);
                            v.notify_saved_state(cx);
                        }
                        v.status_notice = Some(format!("Created thread '{}'", thr.title));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "create thread callback dropped");
            }
        })
        .detach();
    }

    pub fn toggle_archive_selected_thread(&mut self, cx: &mut Context<Self>) {
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let is_archived = self
            .threads
            .iter()
            .find(|t| t.id == tid)
            .is_some_and(|t| t.archived);
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    if is_archived {
                        store.restore_thread(&tid).map_err(|e| e.to_string())
                    } else {
                        store.archive_thread(&tid).map_err(|e| e.to_string())
                    }
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(thr) => {
                        let verb = if thr.archived { "Archived" } else { "Restored" };
                        v.status_notice = Some(format!("{verb} thread '{}'", thr.title));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "archive thread callback dropped");
            }
        })
        .detach();
    }
}
