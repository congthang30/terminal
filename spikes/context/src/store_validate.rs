use serde_json::json;

use crate::digest::canonical_json_digest;
use crate::safety::{validate_details_safety, validate_text_safety};
use crate::store::PublishRequest;
use crate::types::{ConnectionGrant, ContractError, ErrorCode, MAX_BODY_BYTES};

pub(crate) fn validate_publish_payload(req: &PublishRequest) -> Result<(), ContractError> {
    if req.body.trim().is_empty() {
        return Err(ContractError::fatal(ErrorCode::Invalid));
    }
    if req.body.len() > MAX_BODY_BYTES {
        return Err(ContractError::fatal(ErrorCode::TooLarge));
    }
    validate_text_safety(&req.body)?;
    for text in [&req.title, &req.summary].into_iter().flatten() {
        validate_text_safety(text)?;
    }
    for tag in req.tags.as_deref().unwrap_or(&[]) {
        validate_text_safety(tag)?;
    }
    if let Some(details) = &req.details {
        validate_details_safety(details)?;
    }
    Ok(())
}

pub(crate) fn compute_publish_digest(
    grant: &ConnectionGrant,
    req: &PublishRequest,
) -> Result<String, ContractError> {
    let mut parents = req.parents.clone().unwrap_or_default();
    parents.sort();
    parents.dedup();
    let payload = json!({
        "v": 1,
        "workspace_id": grant.workspace_id,
        "thread_id": grant.thread_id,
        "principal": grant.principal,
        "conversation_key": grant.conversation_key,
        "task_id": req.task_id,
        "kind": req.kind,
        "parents": parents,
        "supersedes": req.supersedes,
        "body": req.body,
        "title": req.title,
        "summary": req.summary,
        "tags": req.tags,
        "details": req.details,
    });
    canonical_json_digest(&payload).map_err(|_| ContractError::fatal(ErrorCode::Invalid))
}
