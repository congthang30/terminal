use ct_core::context::{AcquireClaimInput, ContextError};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::tools::BoundAdapterContext;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskListArgs {
    #[serde(default)]
    only_mine: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskUpdateArgs {
    action: String,
    task_id: String,
    expected_revision: Option<i64>,
    fencing_token: Option<i64>,
    result_entry_id: Option<String>,
    reason: Option<String>,
    lease_ms: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ClaimArgs {
    action: String,
    worktree_key: Option<String>,
    rel_path: Option<String>,
    claim_id: Option<String>,
    task_id: Option<String>,
    ttl_ms: Option<i64>,
}

pub(crate) fn handle_task_list(
    ctx: &BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    ctx.store
        .verify_actor_thread_access(&ctx.actor, &ctx.payload.thread_id, false)?;
    let parsed: TaskListArgs = serde_json::from_value(args)
        .map_err(|_| ContextError::invalid("invalid context_task_list arguments"))?;
    let mut tasks = ctx.store.list_tasks(&ctx.payload.thread_id)?;
    if parsed.only_mine {
        tasks.retain(|t| t.target_principal == ctx.actor.principal());
    }
    Ok(json!({ "tasks": tasks }))
}

pub(crate) fn handle_task_update(
    ctx: &mut BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    ctx.store
        .verify_actor_thread_access(&ctx.actor, &ctx.payload.thread_id, true)?;
    let parsed: TaskUpdateArgs = serde_json::from_value(args)
        .map_err(|_| ContextError::invalid("invalid context_task_update arguments"))?;
    let task = match parsed.action.as_str() {
        "accept" => {
            let rev = parsed
                .expected_revision
                .ok_or_else(|| ContextError::invalid("expected_revision required for accept"))?;
            ctx.store
                .accept_task(&ctx.actor, &parsed.task_id, rev, parsed.lease_ms)?
        }
        "start" => {
            let tok = parsed
                .fencing_token
                .ok_or_else(|| ContextError::invalid("fencing_token required for start"))?;
            ctx.store
                .start_task_work(&ctx.actor, &parsed.task_id, tok)?
        }
        "block" => {
            let reason = parsed.reason.as_deref().unwrap_or("blocked by agent");
            let task_check = ctx
                .store
                .list_tasks(&ctx.payload.thread_id)?
                .into_iter()
                .find(|t| t.id == parsed.task_id)
                .ok_or_else(|| ContextError::not_found("task not found"))?;
            if task_check.target_principal != ctx.actor.principal() {
                return Err(ContextError::denied("actor is not target of this task"));
            }
            ctx.store
                .block_task(ctx.actor.principal(), &parsed.task_id, reason)?
        }
        "resume" => {
            let rev = parsed
                .expected_revision
                .ok_or_else(|| ContextError::invalid("expected_revision required for resume"))?;
            ctx.store
                .resume_task(&ctx.actor, &parsed.task_id, rev, parsed.lease_ms)?
        }
        "complete" => {
            let tok = parsed
                .fencing_token
                .ok_or_else(|| ContextError::invalid("fencing_token required for complete"))?;
            let res_id = parsed
                .result_entry_id
                .as_deref()
                .ok_or_else(|| ContextError::invalid("result_entry_id required for complete"))?;
            ctx.store
                .complete_task(&ctx.actor, &parsed.task_id, tok, res_id)?
        }
        "reject" => {
            let rev = parsed
                .expected_revision
                .ok_or_else(|| ContextError::invalid("expected_revision required for reject"))?;
            ctx.store
                .reject_task(&ctx.actor, &parsed.task_id, rev, parsed.reason.as_deref())?
        }
        _ => return Err(ContextError::invalid("unsupported task update action")),
    };
    Ok(json!({ "task": task }))
}

pub(crate) fn handle_claim(
    ctx: &mut BoundAdapterContext,
    args: Value,
) -> Result<Value, ContextError> {
    let parsed: ClaimArgs = serde_json::from_value(args)
        .map_err(|_| ContextError::invalid("invalid context_claim arguments"))?;
    match parsed.action.as_str() {
        "list" => {
            ctx.store
                .verify_actor_thread_access(&ctx.actor, &ctx.payload.thread_id, false)?;
            let mut claims = ctx
                .store
                .list_thread_active_claims(&ctx.payload.thread_id)?;
            if let Some(wt) = parsed.worktree_key.as_deref() {
                claims.retain(|c| c.worktree_key == wt);
            }
            Ok(json!({ "advisory_only": true, "claims": claims }))
        }
        "acquire" => {
            ctx.store
                .verify_actor_thread_access(&ctx.actor, &ctx.payload.thread_id, true)?;
            let rel_path = parsed
                .rel_path
                .ok_or_else(|| ContextError::invalid("rel_path required for acquire"))?;
            let worktree_key = parsed
                .worktree_key
                .unwrap_or_else(|| ctx.payload.workspace_id.as_str().to_string());
            let ttl_ms = parsed.ttl_ms.unwrap_or(10 * 60 * 1000);
            let outcome = ctx.store.acquire_file_claim_as(
                &ctx.actor,
                AcquireClaimInput {
                    thread_id: ctx.payload.thread_id.clone(),
                    worktree_key,
                    rel_path,
                    owner_principal: ctx.actor.principal().to_string(),
                    task_id: parsed.task_id,
                    ttl_ms,
                },
            )?;
            match outcome {
                Ok(claim) => Ok(json!({ "advisory_only": true, "acquired": true, "claim": claim })),
                Err(conflict) => Ok(json!({
                    "advisory_only": true,
                    "acquired": false,
                    "conflict": conflict
                })),
            }
        }
        "release" => {
            let claim_id = parsed
                .claim_id
                .ok_or_else(|| ContextError::invalid("claim_id required for release"))?;
            let released =
                ctx.store
                    .release_file_claim_as(&ctx.actor, &ctx.payload.thread_id, &claim_id)?;
            Ok(json!({ "advisory_only": true, "released": released }))
        }
        _ => Err(ContextError::invalid("unsupported context_claim action")),
    }
}
