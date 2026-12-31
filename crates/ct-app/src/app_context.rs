use std::sync::Arc;

use ct_core::context::{ProviderId, SharedContextHost};
use ct_core::views::agents::AgentCliPreset;
use gpui::{Context, Window};

use crate::app::CtTerminalApp;
use crate::home_view::NewPaneSpec;
use crate::nav::{ActivePopover, NavTabId};

pub(crate) fn make_context_host() -> Arc<SharedContextHost> {
    let host = SharedContextHost::default_location()
        .or_else(|_| {
            SharedContextHost::new(std::env::temp_dir().join("ct-terminal-bootstrap.sock"))
        })
        .unwrap_or_else(|_| {
            match SharedContextHost::new(std::path::PathBuf::from(
                "/tmp/ct-terminal-bootstrap.sock",
            )) {
                Ok(h) => h,
                Err(_) => std::process::abort(),
            }
        });
    Arc::new(host)
}

impl CtTerminalApp {
    pub fn launch_agent_pane(
        &mut self,
        preset: &AgentCliPreset,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.active_popover = ActivePopover::None;
        self.active_tab = NavTabId::Home;
        let ctx_target = self.agents_view.read(cx).active_context_launch_target(cx);
        let is_agy_cmd = preset.command.trim() == "agy";
        let startup_cmd = if preset.command.is_empty() {
            None
        } else if is_agy_cmd && ctx_target.is_some() {
            Some("agy --no-server".to_string())
        } else {
            Some(preset.command.clone())
        };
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
            let host = Arc::clone(&self.context_host);
            let pid_str = pane_id.as_str().to_string();
            let label = preset.name.clone();
            if let Some((ws_id, db_path, tid, thread_title)) = ctx_target {
                self.home_view.update(cx, |h, cx| {
                    h.set_pane_thread_badge(&pid_str, Some(thread_title), cx);
                });
                cx.background_executor()
                    .spawn(async move {
                        if let Err(err) = host.register_managed_pane(
                            pid_str,
                            shell_pid,
                            prov,
                            is_isolated_server,
                            Some((&ws_id, &db_path, &tid, label)),
                        ) {
                            tracing::warn!(error = %err, "managed pane registration failed");
                        }
                    })
                    .detach();
            } else if let Err(err) =
                host.register_managed_pane(pid_str, shell_pid, prov, is_isolated_server, None)
            {
                tracing::debug!(error = %err, "ungranted pane registration skipped");
            }
        }
        cx.notify();
    }
}
