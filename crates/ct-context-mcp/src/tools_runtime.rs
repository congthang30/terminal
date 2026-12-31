use ct_core::context::{
    AgentInstanceId, ContextClock, ContextError, ConversationId, GrantBinding, ProviderId, ThreadId,
};
use ct_core::shared_runtime::{ConversationListFilter, ConversationSearchQuery, LastMessagesQuery};
use serde_json::{Value, json};

use crate::tools::BoundAdapterContext;
use crate::tools_runtime_ctx::{
    handle_context_acknowledge, handle_context_delta, handle_context_get, handle_evidence_get,
};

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

pub(crate) fn authorize_runtime_grant(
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
