use std::io::{self, Read};
use std::path::PathBuf;
use std::process::ExitCode;

use ct_core::context::{
    AgentInstanceId, ContextClock, ContextSessionId, ContextStore, ProviderId, StoreConfig,
    WorkspaceId, acquire_external_session_access,
};
use ct_core::shared_runtime::{
    DeliveryMethod, DeliveryState, RecordDeliveryInput, ResolveContextRequest, TokenBudgetPreset,
    compile_context_package, format_provider_delivery, sync_workspace_native_sessions,
};

use super::runtime_cli::flag_val;

pub(crate) fn run_deliver(args: &[String]) -> ExitCode {
    let (Some(db), Some(ws_raw), Some(provider_raw), Some(inst_raw)) = (
        flag_val(args, "--db"),
        flag_val(args, "--workspace-id"),
        flag_val(args, "--provider"),
        flag_val(args, "--instance-id"),
    ) else {
        eprintln!(
            "usage: --runtime-deliver --db <path> --workspace-id <id> --provider <id> --instance-id <id> [--prompt <text> | stdin hook JSON] [--budget minimal|standard|extended|deep] [--delivery-format plain|codex-hook|claude-hook|json]"
        );
        return ExitCode::from(2);
    };
    let (Ok(ws_id), Ok(provider_id), Ok(instance_id)) = (
        WorkspaceId::parse(ws_raw),
        ProviderId::parse(&provider_raw),
        AgentInstanceId::parse(&inst_raw),
    ) else {
        eprintln!("invalid id parameter");
        return ExitCode::from(2);
    };
    let prompt = match flag_val(args, "--prompt") {
        Some(p) => p,
        None => {
            let mut raw = String::new();
            if io::stdin().read_to_string(&mut raw).is_err() {
                eprintln!("failed reading stdin");
                return ExitCode::from(2);
            }
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
                && let Some(p) = val
                    .get("prompt")
                    .or_else(|| val.get("user_prompt"))
                    .and_then(serde_json::Value::as_str)
            {
                p.to_string()
            } else {
                raw
            }
        }
    };
    let explicit_cses = match flag_val(args, "--context-session") {
        Some(raw) => match ContextSessionId::parse(raw) {
            Ok(id) => Some(id),
            Err(_) => {
                eprintln!("invalid context session id");
                return ExitCode::from(2);
            }
        },
        None => None,
    };
    let db_path = PathBuf::from(db);
    let session_access = match acquire_external_session_access(
        &db_path,
        &ws_id,
        "cli_deliver",
        explicit_cses.as_ref(),
    ) {
        Ok(access) => access,
        Err(e) => {
            eprintln!("context session unavailable: {e}");
            return ExitCode::from(1);
        }
    };
    let (mut store, can_write) =
        match ContextStore::open_existing(&db_path, StoreConfig::for_adapter(ws_id.clone())) {
            Ok(s) => (s, true),
            Err(_) => match ContextStore::open_read_only(&db_path, ws_id) {
                Ok(s) => (s, false),
                Err(e) => {
                    eprintln!("store open failed: {e}");
                    return ExitCode::from(1);
                }
            },
        };
    let now_ms = ContextClock::System.now_ms();
    if can_write
        && let Some(ws_root) = flag_val(args, "--workspace-root")
        && let Err(err) =
            sync_workspace_native_sessions(&mut store, std::path::Path::new(&ws_root), now_ms)
    {
        tracing::debug!(error = %err, "on-demand live session sync skipped");
    }
    let bundle = match store.resolve_context(ResolveContextRequest {
        requesting_instance_id: instance_id.clone(),
        prompt,
        thread_id: None,
        now_ms,
    }) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("resolve failed: {e}");
            return ExitCode::from(3);
        }
    };
    let budget = flag_val(args, "--budget")
        .as_deref()
        .map_or(TokenBudgetPreset::Standard, TokenBudgetPreset::parse_label);
    let pkg = compile_context_package(&bundle, budget, &[]);
    let format = flag_val(args, "--delivery-format").unwrap_or_else(|| "plain".into());
    let method = match format.as_str() {
        "codex-hook" | "claude-hook" => DeliveryMethod::BeforePromptHook,
        "session-start" => DeliveryMethod::SessionStartContext,
        _ => DeliveryMethod::LocalHelper,
    };
    if can_write
        && let Err(err) = store.record_context_delivery(RecordDeliveryInput {
            session_id: None,
            instance_id,
            provider_id,
            delivery_method: method,
            context_revision: pkg.workspace_revision,
            delivery_state: DeliveryState::Delivered,
            token_estimate: pkg.estimated_tokens,
            source_refs: pkg.source_references.clone(),
            delivered_ms: now_ms,
        })
    {
        tracing::debug!(error = %err, "delivery audit log skipped in restricted mode");
    }
    if can_write {
        session_access.touch_activity(now_ms);
    }
    if format == "json" {
        if let Ok(s) = serde_json::to_string_pretty(&pkg) {
            println!("{s}");
        }
    } else {
        println!("{}", format_provider_delivery(&provider_raw, method, &pkg));
    }
    ExitCode::SUCCESS
}
