use std::path::{Path, PathBuf};
use std::sync::Arc;

use ct_core::config_types::SessionState;
use ct_core::context::{
    AgentId, AgentInstanceId, ContextClock, ProviderId, SessionId, WorkspaceId, WorkspaceRegistry,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, NativeIdentityStatus, RegisterAgentInstance,
    SharedStateRuntime, StartSessionInput, TokenBudgetPreset,
};

use crate::app_context::managed_pane_key;
use crate::app_context_launch::build_agent_startup_cmd;

/// Collapses transient session-only runtime launch flags back to their canonical base command
/// so `session.toml` never stores stale `/tmp` paths or oversized inline instructions.
pub(crate) fn canonical_saved_agent_cmd(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "agy" || trimmed == "agy --no-server" || trimmed.starts_with("agy --no-server ") {
        return Some("agy".to_string());
    }
    if trimmed == "codex"
        || trimmed.starts_with("codex -c 'developer_instructions=")
        || trimmed.starts_with("codex -c \"developer_instructions=")
    {
        return Some("codex".to_string());
    }
    if trimmed == "claude" || trimmed.starts_with("claude --append-system-prompt ") {
        return Some("claude".to_string());
    }
    Some(trimmed.to_string())
}

struct RestoredAgentRegistration {
    provider_id: ProviderId,
    instance_id: AgentInstanceId,
    pane_id: String,
    display_name: String,
}

/// Rehydrates restored `agy`/`codex`/`claude` panes with fresh session-only Shared State Runtime
/// launch commands and registers their instances in the workspace SQLite store.
pub(crate) fn prepare_restored_panes_for_runtime(
    session: &mut SessionState,
    shared_runtime: &Arc<SharedStateRuntime>,
) {
    let enabled = session
        .shared_context
        .as_ref()
        .is_some_and(|s| s.is_enabled);
    for pane in &mut session.panes {
        pane.startup_cmd = canonical_saved_agent_cmd(pane.startup_cmd.as_deref());
    }
    if !enabled {
        return;
    }
    let Some((ws_id, db_path)) =
        resolve_workspace_db(&session.active_workspace, &session.workspace_root)
    else {
        return;
    };
    let delivery_budget = session
        .shared_context
        .as_ref()
        .and_then(|s| s.delivery_budget.as_deref())
        .map_or(TokenBudgetPreset::Standard, TokenBudgetPreset::parse_label);
    let runtime_ws = (ws_id.clone(), db_path.clone());
    let workspace_root = session.workspace_root.clone();
    let mut to_register = Vec::new();
    for pane in &mut session.panes {
        let Some(base_cmd) = pane.startup_cmd.clone() else {
            continue;
        };
        if !matches!(base_cmd.as_str(), "agy" | "codex" | "claude") {
            continue;
        }
        let Ok(provider_id) = ProviderId::parse(&base_cmd) else {
            continue;
        };
        let Ok(instance_id) = AgentInstanceId::generate() else {
            continue;
        };
        pane.startup_cmd = build_agent_startup_cmd(
            &base_cmd,
            &base_cmd,
            Some(&runtime_ws),
            &workspace_root,
            Some(&instance_id),
            delivery_budget,
        );
        let display_name = if pane.title.trim().is_empty() {
            base_cmd
        } else {
            pane.title.clone()
        };
        to_register.push(RestoredAgentRegistration {
            provider_id,
            instance_id,
            pane_id: pane.id.clone(),
            display_name,
        });
    }
    if to_register.is_empty() {
        return;
    }
    let host = Arc::clone(shared_runtime);
    let ws_root_c = workspace_root;
    if let Err(err) = std::thread::Builder::new()
        .name("ct-restore-runtime-agents".into())
        .spawn(move || register_restored_agents(&host, &ws_id, &db_path, &ws_root_c, to_register))
    {
        tracing::debug!(error = %err, "restored agent registration thread spawn failed");
    }
}

fn resolve_workspace_db(name: &str, root: &str) -> Option<(WorkspaceId, PathBuf)> {
    let reg = WorkspaceRegistry::default_location().ok()?;
    let ws = reg
        .register_or_resolve(name, root, ContextClock::System.now_ms())
        .ok()?;
    Some((ws.id.clone(), reg.db_path_for(&ws.id)))
}

fn register_restored_agents(
    runtime: &SharedStateRuntime,
    ws_id: &WorkspaceId,
    db_path: &Path,
    workspace_root: &str,
    agents: Vec<RestoredAgentRegistration>,
) {
    let tracked = runtime.run_on_workspace(ws_id, db_path, 512, move |store| {
        let now_ms = store.now_ms();
        let mut sessions = Vec::with_capacity(agents.len());
        for item in agents {
            let agent_id = AgentId::generate()?;
            store.register_agent_instance(RegisterAgentInstance {
                agent_id,
                instance_id: item.instance_id.clone(),
                provider_id: item.provider_id,
                display_name: item.display_name,
                terminal_id: item.pane_id.clone(),
                capabilities: Vec::new(),
                permission_scope: AgentPermissionScope::FullConversationShared,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms,
            })?;
            let session_id = SessionId::generate()?;
            store.start_runtime_session(StartSessionInput {
                session_id: session_id.clone(),
                instance_id: item.instance_id,
                provider_session_id: None,
                terminal_id: item.pane_id.clone(),
                parent_session_id: None,
                current_thread_id: None,
                identity_status: NativeIdentityStatus::Unverified,
                started_at: now_ms,
            })?;
            sessions.push((item.pane_id, session_id));
        }
        if let Err(err) = store.checkpoint_wal() {
            tracing::debug!(error = %err, "wal checkpoint after restored agents skipped");
        }
        Ok(sessions)
    });
    match tracked {
        Ok(sessions) => {
            for (pane_id, session_id) in sessions {
                let key = managed_pane_key(workspace_root, &pane_id);
                if let Err(err) = runtime.track_runtime_session(
                    key,
                    ws_id.clone(),
                    db_path.to_path_buf(),
                    session_id,
                ) {
                    tracing::debug!(error = %err, "track restored runtime session failed");
                }
            }
        }
        Err(err) => tracing::debug!(error = %err, "register restored runtime agents failed"),
    }
}

#[cfg(test)]
mod tests {
    use super::canonical_saved_agent_cmd;
    use crate::app_context_launch::{
        build_agent_startup_cmd, resolve_runtime_helper_bin_with_dir, shell_single_quote,
    };
    use ct_core::context::{AgentInstanceId, WorkspaceId};
    use ct_core::shared_runtime::TokenBudgetPreset;
    use std::path::PathBuf;

    #[test]
    fn builds_session_launch_commands_with_budget_and_preserves_plain_when_disabled() {
        let ws_pair = (
            WorkspaceId::parse("ws_demo123456").unwrap_or_else(|_| unreachable!()),
            PathBuf::from("/tmp/ct test/context.sqlite"),
        );
        let inst = AgentInstanceId::parse("ag_codex_123456").unwrap_or_else(|_| unreachable!());
        let codex = build_agent_startup_cmd(
            "codex",
            "codex",
            Some(&ws_pair),
            "/tmp/my repo",
            Some(&inst),
            TokenBudgetPreset::Extended,
        )
        .unwrap_or_default();
        assert!(codex.contains("--runtime-deliver") && codex.contains("--budget"));
        assert!(codex.contains("extended") && codex.contains("ag_codex_123456"));
        let claude = build_agent_startup_cmd(
            "claude",
            "claude",
            Some(&ws_pair),
            "/tmp/my repo",
            Some(&inst),
            TokenBudgetPreset::Standard,
        )
        .unwrap_or_default();
        let agy = build_agent_startup_cmd(
            "agy",
            "agy",
            Some(&ws_pair),
            "/tmp/my repo",
            Some(&inst),
            TokenBudgetPreset::Deep,
        )
        .unwrap_or_default();
        if cfg!(windows) {
            assert!(codex.starts_with("codex -c \"developer_instructions='"));
            assert!(claude.starts_with("claude --append-system-prompt \""));
            assert!(agy.starts_with("agy --no-server --add-dir \""));
        } else {
            assert!(codex.starts_with("codex -c 'developer_instructions=\""));
            assert!(claude.starts_with("claude --append-system-prompt '"));
            assert!(agy.starts_with("agy --no-server --add-dir '"));
        }
        assert_eq!(shell_single_quote("a'b"), "'a'\\''b'");
        assert_eq!(
            build_agent_startup_cmd(
                "codex",
                "codex",
                None,
                "/tmp/repo",
                None,
                TokenBudgetPreset::Standard,
            )
            .as_deref(),
            Some("codex")
        );
    }

    #[test]
    fn prefers_ct_runtime_and_falls_back_to_ct_context_mcp() {
        let tmp = std::env::temp_dir().join(format!("ct-rt-resolve-{}", std::process::id()));
        if tmp.exists() {
            assert!(std::fs::remove_dir_all(&tmp).is_ok());
        }
        assert!(std::fs::create_dir_all(&tmp).is_ok());
        let (rt_name, mcp_name) = if cfg!(windows) {
            ("ct-runtime.exe", "ct-context-mcp.exe")
        } else {
            ("ct-runtime", "ct-context-mcp")
        };
        assert!(std::fs::write(tmp.join(mcp_name), b"").is_ok());
        assert!(resolve_runtime_helper_bin_with_dir(Some(&tmp)).ends_with(mcp_name));
        assert!(std::fs::write(tmp.join(rt_name), b"").is_ok());
        assert!(resolve_runtime_helper_bin_with_dir(Some(&tmp)).ends_with(rt_name));
        assert!(std::fs::remove_dir_all(&tmp).is_ok());
    }

    #[test]
    fn canonicalizes_transient_agent_launch_commands() {
        assert_eq!(
            canonical_saved_agent_cmd(Some("agy --no-server")).as_deref(),
            Some("agy")
        );
        assert_eq!(
            canonical_saved_agent_cmd(Some("agy --no-server --add-dir '/tmp/ct/agy'")).as_deref(),
            Some("agy")
        );
        assert_eq!(
            canonical_saved_agent_cmd(Some("codex -c 'developer_instructions=\"hi\"'")).as_deref(),
            Some("codex")
        );
        assert_eq!(
            canonical_saved_agent_cmd(Some("claude --append-system-prompt 'hi'")).as_deref(),
            Some("claude")
        );
        assert_eq!(
            canonical_saved_agent_cmd(Some("htop")).as_deref(),
            Some("htop")
        );
    }
}
