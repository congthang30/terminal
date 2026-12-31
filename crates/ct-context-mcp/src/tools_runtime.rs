use ct_core::context::{AgentInstanceId, ContextClock, ContextError, ConversationId, ProviderId};
use ct_core::shared_runtime::{
    ConversationListFilter, ConversationSearchQuery, LastMessagesQuery, RecordAcknowledgementInput,
    ResolveContextRequest, TokenBudgetPreset, compile_context_package,
};
use serde_json::{Value, json};

use crate::tools::BoundAdapterContext;

pub(crate) fn handle_runtime_tool(
    ctx: &mut BoundAdapterContext,
    name: &str,
    args: Value,
) -> Option<Result<Value, ContextError>> {
    match name {
        "workspace_get_state" => Some(handle_workspace_state(ctx)),
        "agent_list" => Some(handle_agent_list(ctx)),
        "conversation_get_latest" => Some(handle_conversation_latest(ctx, args)),
        "conversation_get_messages" => Some(handle_conversation_messages(ctx, args)),
        "conversation_search" => Some(handle_conversation_search(ctx, args)),
        "context_get" => Some(handle_context_get(ctx, args)),
        "context_get_delta" => Some(handle_context_delta(ctx, args)),
        "context_acknowledge" => Some(handle_context_acknowledge(ctx, args)),
        "evidence_get" => Some(handle_evidence_get(ctx)),
        _ => None,
    }
}

fn handle_workspace_state(ctx: &BoundAdapterContext) -> Result<Value, ContextError> {
    let _ = ctx
        .store
        .verify_active_grant_instance(&ctx.payload.grant_id, &ctx.actor)?;
    let ws = ctx.store.workspace_state()?;
    let seq = ctx.store.latest_runtime_event_sequence()?;
    let conflicts = ctx
        .store
        .detect_workspace_conflicts(Some(&ctx.payload.thread_id), ContextClock::System.now_ms())?;
    Ok(json!({
        "workspace_id": ws.id.as_str(),
        "enabled": ws.enabled,
        "workspace_revision": ws.current_revision,
        "latest_event_sequence": seq,
        "conflict_count": conflicts.len(),
    }))
}

fn handle_agent_list(ctx: &BoundAdapterContext) -> Result<Value, ContextError> {
    let _ = ctx
        .store
        .verify_active_grant_instance(&ctx.payload.grant_id, &ctx.actor)?;
    let agents = ctx.store.list_agent_instances()?;
    serde_json::to_value(json!({ "agents": agents }))
        .map_err(|_| ContextError::invalid("agent list encode failed"))
}

fn resolve_caller_instance(
    ctx: &BoundAdapterContext,
    args: &Value,
) -> Result<AgentInstanceId, ContextError> {
    let bound_instance = ctx
        .store
        .verify_active_grant_instance(&ctx.payload.grant_id, &ctx.actor)?;
    if let Some(raw) = args.get("instance_id").and_then(Value::as_str) {
        let requested = AgentInstanceId::parse(raw)?;
        if requested != bound_instance {
            return Err(ContextError::denied(
                "caller cannot impersonate another agent instance",
            ));
        }
    }
    Ok(bound_instance)
}

fn handle_conversation_latest(
    ctx: &BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    let inst = resolve_caller_instance(ctx, &args)?;
    let provider = args
        .get("provider")
        .and_then(Value::as_str)
        .map(ProviderId::parse)
        .transpose()?;
    let thread_id = args
        .get("thread_id")
        .and_then(Value::as_str)
        .map(ct_core::context::ThreadId::parse)
        .transpose()?;
    let conv = ctx.store.get_latest_conversation(ConversationListFilter {
        requesting_instance_id: inst,
        provider_id: provider,
        owner_instance_id: None,
        thread_id,
        since_ms: None,
        until_ms: None,
        limit: 1,
        offset: 0,
    })?;
    serde_json::to_value(json!({ "conversation": conv }))
        .map_err(|_| ContextError::invalid("conversation encode failed"))
}

fn handle_conversation_messages(
    ctx: &BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    let inst = resolve_caller_instance(ctx, &args)?;
    let conv_id = args
        .get("conversation_id")
        .and_then(Value::as_str)
        .map(ConversationId::parse)
        .transpose()?;
    let provider = args
        .get("provider")
        .and_then(Value::as_str)
        .map(ProviderId::parse)
        .transpose()?;
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(20, |n| usize::try_from(n).unwrap_or(20))
        .clamp(1, 100);
    let msgs = ctx.store.get_last_n_messages(LastMessagesQuery {
        requesting_instance_id: inst,
        conversation_id: conv_id,
        provider_id: provider,
        owner_instance_id: None,
        thread_id: None,
        role: None,
        completed_only: true,
        limit,
    })?;
    serde_json::to_value(json!({ "messages": msgs }))
        .map_err(|_| ContextError::invalid("messages encode failed"))
}

fn handle_conversation_search(
    ctx: &BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    let inst = resolve_caller_instance(ctx, &args)?;
    let query = args
        .get("query")
        .and_then(Value::as_str)
        .ok_or_else(|| ContextError::invalid("missing query"))?
        .to_string();
    let provider = args
        .get("provider")
        .and_then(Value::as_str)
        .map(ProviderId::parse)
        .transpose()?;
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(10, |n| usize::try_from(n).unwrap_or(10))
        .clamp(1, 50);
    let hits = ctx
        .store
        .search_conversation_messages(ConversationSearchQuery {
            requesting_instance_id: inst,
            query,
            exact_phrase: args
                .get("exact_phrase")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            provider_id: provider,
            owner_instance_id: None,
            thread_id: None,
            role: None,
            since_ms: None,
            until_ms: None,
            limit,
        })?;
    serde_json::to_value(json!({ "hits": hits }))
        .map_err(|_| ContextError::invalid("search hits encode failed"))
}

fn handle_context_get(ctx: &BoundAdapterContext, args: Value) -> Result<Value, ContextError> {
    let inst = resolve_caller_instance(ctx, &args)?;
    let prompt = args
        .get("prompt")
        .and_then(Value::as_str)
        .ok_or_else(|| ContextError::invalid("missing prompt"))?
        .to_string();
    let budget = args
        .get("budget")
        .and_then(Value::as_str)
        .map_or(TokenBudgetPreset::Standard, TokenBudgetPreset::parse_label);
    let thread_id = args
        .get("thread_id")
        .and_then(Value::as_str)
        .map(ct_core::context::ThreadId::parse)
        .transpose()?;
    let bundle = ctx.store.resolve_context(ResolveContextRequest {
        requesting_instance_id: inst,
        prompt,
        thread_id,
        now_ms: ContextClock::System.now_ms(),
    })?;
    let pkg = compile_context_package(&bundle, budget, &[]);
    serde_json::to_value(pkg).map_err(|_| ContextError::invalid("package encode failed"))
}

fn handle_context_delta(ctx: &BoundAdapterContext, args: Value) -> Result<Value, ContextError> {
    let inst = resolve_caller_instance(ctx, &args)?;
    let after = args
        .get("after_sequence")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(50, |n| usize::try_from(n).unwrap_or(50))
        .clamp(1, 200);
    let delta = ctx.store.get_workspace_delta(&inst, after, limit)?;
    serde_json::to_value(delta).map_err(|_| ContextError::invalid("delta encode failed"))
}

fn handle_context_acknowledge(
    ctx: &mut BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    let inst = resolve_caller_instance(ctx, &args)?;
    let delivery_id = args
        .get("delivery_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ContextError::invalid("missing delivery_id"))?
        .to_string();
    let context_revision = args
        .get("context_revision")
        .and_then(Value::as_i64)
        .ok_or_else(|| ContextError::invalid("missing context_revision"))?;
    let objective = args
        .get("understood_objective")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let ack = ctx
        .store
        .record_context_acknowledgement(RecordAcknowledgementInput {
            delivery_id,
            instance_id: inst,
            context_revision,
            understood_objective: objective,
            requirement_ids: str_array(&args, "requirement_ids"),
            constraints: str_array(&args, "constraints"),
            intended_files: str_array(&args, "intended_files"),
            missing_context: str_array(&args, "missing_context"),
            acked_ms: ContextClock::System.now_ms(),
        })?;
    serde_json::to_value(ack).map_err(|_| ContextError::invalid("ack encode failed"))
}

fn handle_evidence_get(ctx: &BoundAdapterContext) -> Result<Value, ContextError> {
    let _ = ctx
        .store
        .verify_active_grant_instance(&ctx.payload.grant_id, &ctx.actor)?;
    let tests = ctx
        .store
        .list_test_evidence(Some(&ctx.payload.thread_id), 20)?;
    serde_json::to_value(json!({ "test_evidence": tests }))
        .map_err(|_| ContextError::invalid("evidence encode failed"))
}

fn str_array(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect()
        })
        .unwrap_or_default()
}
