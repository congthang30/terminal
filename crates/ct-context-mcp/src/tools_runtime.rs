use ct_core::context::{
    AgentInstanceId, ContextClock, ContextError, ConversationId, GrantBinding, ProviderId, ThreadId,
};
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
        "workspace_get_state" => Some(handle_workspace_state(ctx, &args)),
        "agent_list" => Some(handle_agent_list(ctx, &args)),
        "conversation_get_latest" => Some(handle_conversation_latest(ctx, args)),
        "conversation_get_messages" => Some(handle_conversation_messages(ctx, args)),
        "conversation_search" => Some(handle_conversation_search(ctx, args)),
        "context_get" => Some(handle_context_get(ctx, args)),
        "context_get_delta" => Some(handle_context_delta(ctx, args)),
        "context_acknowledge" => Some(handle_context_acknowledge(ctx, args)),
        "evidence_get" => Some(handle_evidence_get(ctx, &args)),
        _ => None,
    }
}

fn authorize_runtime_grant(
    ctx: &BoundAdapterContext,
    args: &Value,
    require_read_body: bool,
    require_write: bool,
) -> Result<GrantBinding, ContextError> {
    let grant = ctx
        .store
        .verify_active_grant(&ctx.payload.grant_id, &ctx.actor)?;
    if grant.scope.single_doc_ref.is_some() {
        return Err(ContextError::denied(
            "single-document grant cannot access runtime tools",
        ));
    }
    if !grant.scope.can_read_list && !grant.scope.can_read_metadata {
        return Err(ContextError::denied("grant lacks read permission"));
    }
    if require_read_body && !grant.scope.can_read_body {
        return Err(ContextError::denied("grant lacks body read permission"));
    }
    if require_write && grant.scope.allowed_write_kinds.is_empty() {
        return Err(ContextError::denied(
            "read-only grant cannot mutate runtime state",
        ));
    }
    if let Some(raw) = args.get("instance_id").and_then(Value::as_str)
        && AgentInstanceId::parse(raw)? != grant.instance_id
    {
        return Err(ContextError::denied(
            "caller cannot impersonate another agent instance",
        ));
    }
    if let Some(raw_tid) = args.get("thread_id").and_then(Value::as_str)
        && ThreadId::parse(raw_tid)? != grant.thread_id
    {
        return Err(ContextError::denied(
            "grant is restricted to its authorized thread",
        ));
    }
    Ok(grant)
}

fn handle_workspace_state(ctx: &BoundAdapterContext, args: &Value) -> Result<Value, ContextError> {
    let grant = authorize_runtime_grant(ctx, args, false, false)?;
    let ws = ctx.store.workspace_state()?;
    let seq = ctx.store.latest_runtime_event_sequence()?;
    let conflicts = ctx
        .store
        .detect_workspace_conflicts(Some(&grant.thread_id), ContextClock::System.now_ms())?;
    Ok(json!({
        "workspace_id": ws.id.as_str(),
        "enabled": ws.enabled,
        "workspace_revision": ws.current_revision,
        "latest_event_sequence": seq,
        "conflict_count": conflicts.len(),
    }))
}

fn handle_agent_list(ctx: &BoundAdapterContext, args: &Value) -> Result<Value, ContextError> {
    let _ = authorize_runtime_grant(ctx, args, false, false)?;
    serde_json::to_value(json!({ "agents": ctx.store.list_agent_instances()? }))
        .map_err(|_| ContextError::invalid("agent list encode failed"))
}

fn handle_conversation_latest(
    ctx: &BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    let grant = authorize_runtime_grant(ctx, &args, false, false)?;
    let provider = args
        .get("provider")
        .and_then(Value::as_str)
        .map(ProviderId::parse)
        .transpose()?;
    let conv = ctx.store.get_latest_conversation(ConversationListFilter {
        requesting_instance_id: grant.instance_id,
        provider_id: provider,
        owner_instance_id: None,
        thread_id: Some(grant.thread_id),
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
    let grant = authorize_runtime_grant(ctx, &args, true, false)?;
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
        requesting_instance_id: grant.instance_id,
        conversation_id: conv_id,
        provider_id: provider,
        owner_instance_id: None,
        thread_id: Some(grant.thread_id),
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
    let grant = authorize_runtime_grant(ctx, &args, true, false)?;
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
            requesting_instance_id: grant.instance_id,
            query,
            exact_phrase: args
                .get("exact_phrase")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            provider_id: provider,
            owner_instance_id: None,
            thread_id: Some(grant.thread_id),
            role: None,
            since_ms: None,
            until_ms: None,
            limit,
        })?;
    serde_json::to_value(json!({ "hits": hits }))
        .map_err(|_| ContextError::invalid("search hits encode failed"))
}

fn handle_context_get(ctx: &BoundAdapterContext, args: Value) -> Result<Value, ContextError> {
    let grant = authorize_runtime_grant(ctx, &args, true, false)?;
    let prompt = args
        .get("prompt")
        .and_then(Value::as_str)
        .ok_or_else(|| ContextError::invalid("missing prompt"))?
        .to_string();
    let budget = args
        .get("budget")
        .and_then(Value::as_str)
        .map_or(TokenBudgetPreset::Standard, TokenBudgetPreset::parse_label);
    let bundle = ctx.store.resolve_context(ResolveContextRequest {
        requesting_instance_id: grant.instance_id,
        prompt,
        thread_id: Some(grant.thread_id),
        now_ms: ContextClock::System.now_ms(),
    })?;
    let pkg = compile_context_package(&bundle, budget, &[]);
    serde_json::to_value(pkg).map_err(|_| ContextError::invalid("package encode failed"))
}

fn handle_context_delta(ctx: &BoundAdapterContext, args: Value) -> Result<Value, ContextError> {
    let grant = authorize_runtime_grant(ctx, &args, true, false)?;
    let after = args
        .get("after_sequence")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .map_or(50, |n| usize::try_from(n).unwrap_or(50))
        .clamp(1, 200);
    let mut delta = ctx
        .store
        .get_workspace_delta(&grant.instance_id, after, limit)?;
    let tid_str = grant.thread_id.as_str();
    delta.events.retain(|ev| {
        ev.correlation_id.as_deref() == Some(tid_str)
            || ev.payload_json.contains(tid_str)
            || ev.actor_id.as_deref() == Some(grant.instance_id.as_str())
    });
    serde_json::to_value(delta).map_err(|_| ContextError::invalid("delta encode failed"))
}

fn handle_context_acknowledge(
    ctx: &mut BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    let grant = authorize_runtime_grant(ctx, &args, false, true)?;
    let delivery_id = args
        .get("delivery_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ContextError::invalid("missing delivery_id"))?
        .to_string();
    let owned = ctx
        .store
        .list_context_deliveries(Some(&grant.instance_id), 200)?
        .into_iter()
        .any(|d| d.delivery_id == delivery_id);
    if !owned {
        return Err(ContextError::denied(
            "delivery_id does not belong to authenticated agent instance",
        ));
    }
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
            instance_id: grant.instance_id,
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

fn handle_evidence_get(ctx: &BoundAdapterContext, args: &Value) -> Result<Value, ContextError> {
    let grant = authorize_runtime_grant(ctx, args, false, false)?;
    let tests = ctx.store.list_test_evidence(Some(&grant.thread_id), 20)?;
    serde_json::to_value(json!({ "test_evidence": tests }))
        .map_err(|_| ContextError::invalid("evidence encode failed"))
}

fn str_array(args: &Value, key: &str) -> Vec<String> {
    args.get(key)
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}
