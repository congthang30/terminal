use std::sync::Arc;

use ct_core::context::{
    AgentInstanceId, ConnectionId, CreateGrantInput, DEFAULT_GRANT_TTL_MS, GrantId, GrantScope,
    SINGLE_DOC_TTL_MS,
};
use gpui::Context;

use crate::views::context_view::ContextPanelView;

impl ContextPanelView {
    pub fn grant_agent_pane_to_selected_thread(
        &mut self,
        pane_id: String,
        agent_label: String,
        cx: &mut Context<Self>,
    ) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            self.error_notice = Some("Select a thread first.".into());
            cx.notify();
            return;
        };
        let thread_title = self
            .selected_thread_title()
            .unwrap_or_else(|| tid.as_str().into());
        let principal = format!("{agent_label}:{pane_id}");
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    let inst = AgentInstanceId::generate().map_err(|e| e.to_string())?;
                    let conn = ConnectionId::generate().map_err(|e| e.to_string())?;
                    store
                        .grant_access(CreateGrantInput {
                            thread_id: tid,
                            principal,
                            instance_id: inst,
                            connection_id: conn,
                            conversation_key: None,
                            scope: GrantScope::read_write_all(),
                            ttl_ms: DEFAULT_GRANT_TTL_MS,
                        })
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(_) => {
                        let cb = Arc::clone(&v.on_pane_badge);
                        cb(pane_id, Some(thread_title.clone()), cx);
                        v.status_notice =
                            Some(format!("Granted '{thread_title}' to {agent_label}"));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "grant callback dropped");
            }
        })
        .detach();
    }

    pub fn approve_single_doc_for_selected_entry(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(tid) = self.selected_thread_id.clone() else {
            return;
        };
        let Some(entry_ref) = self
            .selected_entry
            .as_ref()
            .map(|e| e.meta.entry_ref.clone())
        else {
            return;
        };
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    let inst = AgentInstanceId::generate().map_err(|e| e.to_string())?;
                    let conn = ConnectionId::generate().map_err(|e| e.to_string())?;
                    store
                        .grant_access(CreateGrantInput {
                            thread_id: tid,
                            principal: "single-doc-unverified".to_string(),
                            instance_id: inst,
                            connection_id: conn,
                            conversation_key: None,
                            scope: GrantScope::single_document(entry_ref),
                            ttl_ms: SINGLE_DOC_TTL_MS,
                        })
                        .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(g) => {
                        v.status_notice = Some(format!(
                            "Approved 1-time 60s single-doc grant ({})",
                            g.id.as_str()
                        ));
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "single-doc approve callback dropped");
            }
        })
        .detach();
    }

    pub fn revoke_grant_by_id(&mut self, grant_id: GrantId, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let gen_id = self.generation;
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let mut store = Self::open_existing_store(&ws_id, &path)?;
                    store.revoke_grant(&grant_id).map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.generation != gen_id {
                    return;
                }
                match res {
                    Ok(_) => {
                        v.status_notice = Some("Grant revoked.".into());
                        v.refresh_workspace_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "revoke callback dropped");
            }
        })
        .detach();
    }
}
