use std::sync::Arc;

use ct_core::config::workspace_session_slug;
use ct_core::context::{AgentId, AgentInstanceId, ProviderId, SessionId};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, NativeIdentityStatus, RegisterAgentInstance,
    SharedStateRuntime, StartSessionInput,
};
use ct_core::views::agents::AgentCliPreset;
use gpui::{Context, Window};

use crate::app::CtTerminalApp;
use crate::app_context_launch::build_agent_startup_cmd;
use crate::home_view::{NewPaneSpec, PaneClosedCallback};
use crate::nav::NavTabId;

pub(crate) fn managed_pane_key(workspace_root: &str, pane_id: &str) -> String {
    format!("{}:{pane_id}", workspace_session_slug("ws", workspace_root))
}

pub(crate) fn pane_closed_callback(
    workspace_root: String,
    host: Arc<SharedStateRuntime>,
) -> PaneClosedCallback {
    Arc::new(move |pane_id| {
        let key = managed_pane_key(&workspace_root, &pane_id);
        let host_c = Arc::clone(&host);
        if let Err(err) = std::thread::Builder::new()
            .name("ct-pane-close-revoke".into())
            .spawn(move || host_c.unregister_managed_pane(&key))
        {
            tracing::debug!(error = %err, "pane close unregister thread spawn failed");
        }
    })
}

pub(crate) fn make_shared_runtime() -> Arc<SharedStateRuntime> {
    let uid = ct_core::pty::platform_ipc::current_uid();
    let fallback = std::env::temp_dir()
        .join(format!("ct-terminal-uid-{uid}"))
        .join("bootstrap.sock");
    let cfg = ct_core::context::RuntimeConfig::default();
    let host = SharedStateRuntime::default_location()
        .or_else(|_| SharedStateRuntime::new_with_config(fallback, cfg))
        .unwrap_or_else(|_| std::process::abort());
    Arc::new(host)
}

#[allow(
    clippy::too_many_arguments,
    reason = "registers a launched agent pane into the workspace shared runtime"
)]
fn register_runtime_agent(
    runtime: &SharedStateRuntime,
    runtime_ws: Option<&(ct_core::context::WorkspaceId, std::path::PathBuf)>,
    thread_id: Option<ct_core::context::ThreadId>,
    provider_id: Option<ProviderId>,
    preallocated_instance: Option<AgentInstanceId>,
    terminal_key: &str,
    terminal_id: &str,
    display_name: &str,
) -> Result<(), ct_core::context::ContextError> {
    let (Some((workspace_id, db_path)), Some(provider_id)) = (runtime_ws, provider_id) else {
        return Ok(());
    };
    let instance_id = match preallocated_instance {
        Some(id) => id,
        None => AgentInstanceId::parse(format!("ag_{}_{}", provider_id.as_str(), terminal_id))?,
    };
    let agent_id = AgentId::parse(format!("agent_{}_{}", provider_id.as_str(), terminal_id))?;
    let terminal_id = terminal_id.to_string();
    let display_name = display_name.to_string();
    let workspace_id = workspace_id.clone();
    let db_path = db_path.clone();
    let session_id = runtime.run_on_workspace(&workspace_id, &db_path, 512, move |store| {
        let now_ms = store.now_ms();
        store.register_agent_instance(RegisterAgentInstance {
            agent_id,
            instance_id: instance_id.clone(),
            provider_id,
            display_name,
            terminal_id: terminal_id.clone(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::FullConversationShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms,
        })?;
        let session_id = SessionId::generate()?;
        store.start_runtime_session(StartSessionInput {
            session_id: session_id.clone(),
            instance_id,
            provider_session_id: None,
            terminal_id,
            parent_session_id: None,
            current_thread_id: thread_id,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: now_ms,
        })?;
        if let Err(err) = store.checkpoint_wal() {
            tracing::debug!(error = %err, "wal checkpoint after agent register skipped");
        }
        Ok(session_id)
    })?;
    if let Err(error) = runtime.track_runtime_session(
        terminal_key.to_string(),
        workspace_id.clone(),
        db_path.clone(),
        session_id.clone(),
    ) {
        runtime.run_on_workspace(&workspace_id, &db_path, 128, move |store| {
            store.end_runtime_session(&session_id, store.now_ms())
        })?;
        return Err(error);
    }
    Ok(())
}

impl CtTerminalApp {
    pub(crate) fn poll_context_sync_now(&self, cx: &mut Context<Self>) {
        self.agents_view
            .update(cx, |v, cx| v.poll_context_sync_async(cx));
    }

    pub(crate) fn send_text_to_focused_pane(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<String, String> {
        let home = self.home_view.read(cx);
        let Some((term, label)) = home
            .panes
            .iter()
            .find(|p| home.focused_pane_id.as_ref() == Some(&p.id))
            .map(|p| (p.terminal.clone(), p.title.clone()))
        else {
            return Err("No focused Home pane. Open or focus a pane in Home first.".into());
        };
        term.update(cx, |t, _| t.write_text_without_enter(text))?;
        let target = if label.trim().is_empty() {
            "Shell".into()
        } else {
            label
        };
        let notice = format!("Pasted to '{target}' (without Enter)");
        self.transient_notice = Some((notice, std::time::Instant::now()));
        self.select_tab(NavTabId::Home, window, cx);
        Ok(target)
    }

    pub fn launch_agent_pane(
        &mut self,
        preset: &AgentCliPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_tab(NavTabId::Home, window, cx);
        let ctx_target = self.agents_view.read(cx).active_context_launch_target(cx);
        let runtime_ws = self
            .agents_view
            .read(cx)
            .active_runtime_workspace(cx)
            .or_else(|| {
                ctx_target
                    .as_ref()
                    .map(|(ws_id, db, _, _)| (ws_id.clone(), db.clone()))
            });
        let launch_instance_id = runtime_ws
            .as_ref()
            .and_then(|_| AgentInstanceId::generate().ok());
        let delivery_budget = self.agents_view.read(cx).active_delivery_budget(cx);
        let is_agy_cmd = preset.command.trim() == "agy";
        let startup_cmd = build_agent_startup_cmd(
            &preset.id,
            &preset.command,
            runtime_ws.as_ref(),
            &self.workspace_root,
            launch_instance_id.as_ref(),
            delivery_budget,
        );
        let is_isolated_server = !is_agy_cmd
            || startup_cmd
                .as_deref()
                .is_some_and(|c| c.contains("--no-server"));
        let spec = NewPaneSpec {
            title: if preset.command.is_empty() {
                String::new()
            } else {
                preset.name.clone()
            },
            icon: preset.icon.clone(),
            watermark: preset.watermark.clone(),
            cwd: Some(self.workspace_root.clone()),
            startup_cmd,
        };
        let (pane_id, shell_pid) = self
            .home_view
            .update(cx, |home, cx| home.add_pane(spec, window, cx));
        if !preset.command.is_empty() && shell_pid > 0 {
            let prov = ProviderId::parse(preset.id.to_ascii_lowercase()).ok();
            let host = Arc::clone(&self.shared_runtime);
            let pid_str = pane_id.as_str().to_string();
            let pane_key = managed_pane_key(&self.workspace_root, &pid_str);
            let pane_key_for_session = pane_key.clone();
            let label = preset.name.clone();
            let mcp_on = ctx_target
                .as_ref()
                .is_some_and(|(ws_id, ..)| host.is_workspace_mcp_enabled(ws_id));
            if mcp_on && let Some((_, _, _, ref thread_title)) = ctx_target {
                let pending = crate::views::context_state::format_pane_badge(
                    thread_title,
                    crate::views::context_state::PaneBadgePhase::Connecting,
                );
                self.home_view.update(cx, |h, cx| {
                    h.set_pane_thread_badge(&pid_str, Some(pending), cx);
                });
            }
            let weak_app = cx.weak_entity();
            let ws_name = self.profile_name.clone();
            let ws_root = self.workspace_root.clone();
            let pid_cb = pid_str;
            let pid_for_register = pid_cb.clone();
            let label_for_register = label.clone();
            cx.spawn(async move |_, cx| {
                let thread_title = if mcp_on {
                    ctx_target.as_ref().map(|(_, _, _, t)| t.clone())
                } else {
                    None
                };
                let thread_id = ctx_target.as_ref().map(|(_, _, tid, _)| tid.clone());
                let (runtime_res, mcp_res) = cx
                    .background_executor()
                    .spawn(async move {
                        let runtime_res = register_runtime_agent(
                            &host,
                            runtime_ws.as_ref(),
                            thread_id,
                            prov.clone(),
                            launch_instance_id,
                            &pane_key_for_session,
                            &pid_for_register,
                            &label_for_register,
                        )
                        .map_err(|error| error.to_string());
                        let ws_mcp_on = ctx_target
                            .as_ref()
                            .is_some_and(|(ws_id, ..)| host.is_workspace_mcp_enabled(ws_id));
                        let mcp_res = if ws_mcp_on {
                            let auth = ctx_target.as_ref().map(|(ws_id, db_path, tid, _)| {
                                (ws_id, db_path.as_path(), tid, label)
                            });
                            host.register_managed_pane(
                                pane_key,
                                shell_pid,
                                prov,
                                is_isolated_server,
                                auth,
                            )
                            .map(|_| ())
                            .map_err(|e| e.to_string())
                        } else {
                            Ok(())
                        };
                        (runtime_res, mcp_res)
                    })
                    .await;
                if let Err(err) = weak_app.update(cx, |app, cx| {
                    if app.profile_name != ws_name || app.workspace_root != ws_root {
                        return;
                    }
                    if let Some(ref title) = thread_title {
                        let badge = match &mcp_res {
                            Ok(()) => Some(crate::views::context_state::format_pane_badge(
                                title,
                                crate::views::context_state::PaneBadgePhase::ReadOnly,
                            )),
                            Err(_) => Some(crate::views::context_state::format_pane_badge(
                                title,
                                crate::views::context_state::PaneBadgePhase::Error,
                            )),
                        };
                        app.home_view.update(cx, |h, cx| {
                            h.set_pane_thread_badge(&pid_cb, badge, cx);
                        });
                    }
                }) {
                    tracing::debug!(error = %err, "managed pane badge update dropped");
                }
                if let Err(err) = runtime_res {
                    tracing::warn!(error = %err, "runtime agent registration failed");
                }
                if let Err(err) = mcp_res {
                    tracing::warn!(error = %err, "managed MCP pane registration failed");
                }
            })
            .detach();
        }
        cx.notify();
    }
}
