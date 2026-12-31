use std::path::PathBuf;
use std::sync::Arc;

use ct_core::context::{AgentInstanceId, ContextClock, ConversationId};
use ct_core::shared_runtime::{
    ConversationListFilter, ProjectionConfig, ReadConversationInput, ResolveContextRequest,
    compile_context_package, generate_shared_context_projections,
};
use gpui::Context;

use crate::views::context_view::ContextPanelView;

impl ContextPanelView {
    pub fn refresh_runtime_panel_async(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        self.runtime_state.is_loading = true;
        let epoch = self.workspace_epoch;
        let preferred_reader = self.runtime_state.selected_inspect_agent_id.clone();
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let health = host
                        .health_report(&ws_id, &path)
                        .map_err(|e| e.to_string())?;
                    let (agents, convs, conflicts) = host
                        .run_on_workspace(&ws_id, &path, 1024, move |store| {
                            let agents = store.list_agent_instances()?;
                            let reader = preferred_reader
                                .filter(|id| agents.iter().any(|a| &a.instance_id == id))
                                .or_else(|| agents.first().map(|a| a.instance_id.clone()));
                            let convs = if let Some(reader_id) = reader {
                                store.list_authorized_conversations(ConversationListFilter {
                                    requesting_instance_id: reader_id,
                                    provider_id: None,
                                    owner_instance_id: None,
                                    thread_id: None,
                                    since_ms: None,
                                    until_ms: None,
                                    limit: 50,
                                    offset: 0,
                                })?
                            } else {
                                Vec::new()
                            };
                            let conflicts =
                                store.detect_workspace_conflicts(None, store.now_ms())?;
                            Ok((agents, convs, conflicts))
                        })
                        .map_err(|e| e.to_string())?;
                    Ok::<_, String>((health, agents, convs, conflicts))
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                v.runtime_state.is_loading = false;
                match res {
                    Ok((health, agents, convs, conflicts)) => {
                        v.runtime_state.health = Some(health);
                        v.runtime_state.agents = agents;
                        v.runtime_state.conversations = convs;
                        v.runtime_state.conflicts = conflicts;
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "runtime panel refresh callback dropped");
            }
        })
        .detach();
    }

    pub fn load_conversation_messages_async(
        &mut self,
        conv_id: ConversationId,
        owner_id: AgentInstanceId,
        cx: &mut Context<Self>,
    ) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        self.runtime_state.conversation_seq = self.runtime_state.conversation_seq.wrapping_add(1);
        let cseq = self.runtime_state.conversation_seq;
        self.runtime_state.selected_conversation_id = Some(conv_id.clone());
        self.runtime_state.selected_messages.clear();
        let reader_id = self
            .runtime_state
            .selected_inspect_agent_id
            .clone()
            .unwrap_or(owner_id);
        let expected_conv = conv_id.clone();
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 1024, move |store| {
                        store.read_conversation_messages(ReadConversationInput {
                            conversation_id: conv_id,
                            requesting_instance_id: reader_id,
                            offset: 0,
                            limit: 50,
                        })
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch
                    || v.runtime_state.conversation_seq != cseq
                    || v.runtime_state.selected_conversation_id.as_ref() != Some(&expected_conv)
                {
                    return;
                }
                match res {
                    Ok(page) => v.runtime_state.selected_messages = page.messages,
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "conversation messages callback dropped");
            }
        })
        .detach();
    }

    pub fn delete_selected_conversation_async(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(conv_id) = self.runtime_state.selected_conversation_id.clone() else {
            return;
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 256, move |store| {
                        store.delete_conversation(&conv_id, None, ContextClock::System.now_ms())
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(_) => {
                        v.runtime_state.selected_conversation_id = None;
                        v.runtime_state.selected_messages.clear();
                        v.status_notice = Some("Conversation deleted and purged from FTS.".into());
                        v.refresh_runtime_panel_async(cx);
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "delete conversation callback dropped");
            }
        })
        .detach();
    }

    pub fn toggle_mcp_adapter_mode(&mut self, cx: &mut Context<Self>) {
        let next = !self.runtime_state.mcp_enabled;
        let res = match (&self.workspace_id, &self.db_path) {
            (Some(ws_id), Some(db_path)) => {
                self.shared_runtime
                    .set_workspace_mcp_enabled(ws_id, Some(db_path), next)
            }
            _ => self.shared_runtime.set_mcp_enabled(next),
        };
        match res {
            Ok(()) => {
                self.runtime_state.mcp_enabled = next;
                if !next {
                    self.pending_pairs.clear();
                    self.live_connections.clear();
                    self.pairing_window_open = false;
                }
                self.notify_saved_state(cx);
                self.status_notice = Some(if next {
                    "MCP adapter enabled for this workspace.".into()
                } else {
                    "MCP adapter disabled and workspace grants revoked (Runtime stays active)."
                        .into()
                });
                self.refresh_runtime_panel_async(cx);
            }
            Err(err) => self.error_notice = Some(err.to_string()),
        }
        cx.notify();
    }

    pub fn generate_projections_async(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let root = PathBuf::from(self.workspace_root.clone());
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    let cfg = ProjectionConfig::for_workspace_root(&root);
                    host.run_on_workspace(&ws_id, &path, 1024, move |store| {
                        generate_shared_context_projections(store, &cfg)
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(rep) => {
                        v.status_notice = Some(format!(
                            "Generated .ct-context/: {} written, {} unchanged, {} cleaned (rev {}).",
                            rep.files_written,
                            rep.files_skipped_unchanged,
                            rep.files_removed,
                            rep.workspace_revision
                        ));
                    }
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "projection callback dropped");
            }
        })
        .detach();
    }

    pub fn inspect_compiled_context_async(&mut self, cx: &mut Context<Self>) {
        let Some((ws_id, path)) = self.workspace_id.clone().zip(self.db_path.clone()) else {
            return;
        };
        let Some(selected_id) = self.runtime_state.selected_inspect_agent_id.clone() else {
            self.error_notice =
                Some("Select an Agent Instance above before inspecting compiled context.".into());
            cx.notify();
            return;
        };
        let budget = self.runtime_state.budget_preset;
        let prompt = {
            let q = self.search_input.read(cx).value().trim().to_string();
            if q.is_empty() {
                "Summarize latest authorized workspace conversations and decisions".into()
            } else {
                q
            }
        };
        let epoch = self.workspace_epoch;
        let host = Arc::clone(&self.shared_runtime);
        cx.spawn(async move |this, cx| {
            let res = cx
                .background_executor()
                .spawn(async move {
                    host.run_on_workspace(&ws_id, &path, 1024, move |store| {
                        let bundle = store.resolve_context(ResolveContextRequest {
                            requesting_instance_id: selected_id,
                            prompt,
                            thread_id: None,
                            now_ms: store.now_ms(),
                        })?;
                        Ok(compile_context_package(&bundle, budget, &[]))
                    })
                    .map_err(|e| e.to_string())
                })
                .await;
            if let Err(err) = this.update(cx, |v, cx| {
                if v.workspace_epoch != epoch {
                    return;
                }
                match res {
                    Ok(pkg) => v.runtime_state.compiled_preview = Some(pkg),
                    Err(msg) => v.error_notice = Some(msg),
                }
                cx.notify();
            }) {
                tracing::debug!(error = %err, "context inspector callback dropped");
            }
        })
        .detach();
    }
}
