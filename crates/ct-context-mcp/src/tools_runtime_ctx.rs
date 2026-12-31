use ct_core::context::{ContextClock, ContextError};
use ct_core::shared_runtime::{
    DeliveryMethod, DeliveryState, RecordAcknowledgementInput, RecordDeliveryInput,
    ResolveContextRequest, TokenBudgetPreset, compile_context_package,
};
use serde_json::{Value, json};

use crate::tools::BoundAdapterContext;
use crate::tools_runtime::authorize_runtime_grant;

pub(crate) fn handle_context_get(
    ctx: &mut BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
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
    let now_ms = ContextClock::System.now_ms();
    let bundle = ctx.store.resolve_context(ResolveContextRequest {
        requesting_instance_id: grant.instance_id.clone(),
        prompt,
        thread_id: Some(grant.thread_id),
        now_ms,
    })?;
    let pkg = compile_context_package(&bundle, budget, &[]);
    let provider_id = ctx
        .store
        .get_agent_instance(&grant.instance_id)?
        .provider_id;
    let delivery = ctx.store.record_context_delivery(RecordDeliveryInput {
        session_id: None,
        instance_id: grant.instance_id,
        provider_id,
        delivery_method: DeliveryMethod::McpRetrieval,
        context_revision: pkg.workspace_revision,
        delivery_state: DeliveryState::Delivered,
        token_estimate: pkg.estimated_tokens,
        source_refs: pkg.source_references.clone(),
        delivered_ms: now_ms,
    })?;
    let mut val =
        serde_json::to_value(pkg).map_err(|_| ContextError::invalid("package encode failed"))?;
    if let Some(obj) = val.as_object_mut() {
        obj.insert("delivery_id".into(), Value::String(delivery.delivery_id));
    }
    Ok(val)
}

pub(crate) fn handle_context_delta(
    ctx: &BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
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
    let delta = ctx.store.get_workspace_delta_for_thread(
        &grant.instance_id,
        Some(&grant.thread_id),
        after,
        limit,
    )?;
    serde_json::to_value(delta).map_err(|_| ContextError::invalid("delta encode failed"))
}

pub(crate) fn handle_context_acknowledge(
    ctx: &mut BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    let grant = authorize_runtime_grant(ctx, &args, false, true)?;
    let delivery_id = args
        .get("delivery_id")
        .and_then(Value::as_str)
        .ok_or_else(|| ContextError::invalid("missing delivery_id"))?
        .to_string();
    let Some(delivery) = ctx.store.get_context_delivery(&delivery_id)? else {
        return Err(ContextError::denied(
            "delivery_id not found for authenticated agent instance",
        ));
    };
    if delivery.instance_id != grant.instance_id {
        return Err(ContextError::denied(
            "delivery_id does not belong to authenticated agent instance",
        ));
    }
    let context_revision = args
        .get("context_revision")
        .and_then(Value::as_i64)
        .ok_or_else(|| ContextError::invalid("missing context_revision"))?;
    if delivery.context_revision != context_revision {
        return Err(ContextError::denied(
            "context_revision does not match recorded delivery revision",
        ));
    }
    let now_ms = ContextClock::System.now_ms();
    let ack = ctx
        .store
        .record_context_acknowledgement(RecordAcknowledgementInput {
            delivery_id: delivery_id.clone(),
            instance_id: grant.instance_id,
            context_revision,
            understood_objective: args
                .get("understood_objective")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            requirement_ids: str_array(&args, "requirement_ids"),
            constraints: str_array(&args, "constraints"),
            intended_files: str_array(&args, "intended_files"),
            missing_context: str_array(&args, "missing_context"),
            acked_ms: now_ms,
        })?;
    ctx.store
        .update_delivery_state(&delivery_id, DeliveryState::Acknowledged, now_ms)?;
    serde_json::to_value(ack).map_err(|_| ContextError::invalid("ack encode failed"))
}

pub(crate) fn handle_evidence_get(
    ctx: &BoundAdapterContext,
    args: &Value,
) -> Result<Value, ContextError> {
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
