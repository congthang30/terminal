use serde_json::json;

use crate::digest::canonical_json_digest;
use crate::safety::{validate_details_safety, validate_text_safety};
use crate::store::{OracleStore, PublishOutput, PublishRequest, StoredEntry, StoredReceipt};
use crate::store_search::entry_visible_to;
use crate::types::{
    ConnectionGrant, ContextRef, ContractError, DUPLICATE_WINDOW_MS, EntrySource, ErrorCode,
    Freshness, Lifecycle, MAX_BODY_BYTES, VerificationStatus,
};

impl OracleStore {
    pub fn publish(
        &mut self,
        connection_id: &str,
        namespace: &str,
        operation_key: &str,
        req: &PublishRequest,
    ) -> Result<PublishOutput, ContractError> {
        let grant = self.active_grant(connection_id)?;
        if !grant.writable_kinds.contains(&req.kind) {
            return Err(ContractError::fatal(ErrorCode::ConsentRequired));
        }
        validate_publish_payload(req)?;
        let digest = compute_publish_digest(&grant, req)?;
        if let Some(replayed) =
            self.check_receipt_replay(&grant, namespace, operation_key, &digest)?
        {
            return Ok(replayed);
        }
        self.check_recent_duplicate(&grant, operation_key, &digest)?;
        self.validate_parents(&grant, req.parents.as_deref())?;
        let (series, next_ver) = self.prepare_supersede(&grant, req.supersedes.as_ref())?;
        let payload_bytes = req.body.len() + 256;
        self.check_quota(&grant.workspace_id, payload_bytes)?;
        let rev = self.allocate_revision(&grant.workspace_id)?;
        let new_ref = self.commit_entry(&grant, req, series, next_ver, rev, payload_bytes);
        self.receipts.push(StoredReceipt {
            workspace_id: grant.workspace_id.clone(),
            thread_id: grant.thread_id.clone(),
            principal: grant.principal.clone(),
            namespace: namespace.to_string(),
            operation_key: operation_key.to_string(),
            digest,
            reference: new_ref.clone(),
            committed_revision: rev,
            created_ms: self.now_ms,
        });
        Ok(PublishOutput {
            reference: new_ref,
            committed_revision: rev,
            replayed: false,
        })
    }

    pub fn delete_entry(
        &mut self,
        workspace_id: &str,
        thread_id: &str,
        reference: &ContextRef,
    ) -> Result<u64, ContractError> {
        let rev = self.allocate_revision(workspace_id)?;
        let entry = self
            .entries
            .iter_mut()
            .find(|e| {
                e.workspace_id == workspace_id
                    && e.thread_id == thread_id
                    && e.reference == *reference
            })
            .ok_or_else(|| ContractError::fatal(ErrorCode::NotFound))?;
        entry.lifecycle = Lifecycle::Deleted;
        entry.changed_revision = rev;
        entry.deleted_revision = Some(rev);
        entry.body = None;
        entry.details = None;
        entry.title = None;
        entry.summary = None;
        entry.tags.clear();
        Ok(rev)
    }

    fn check_receipt_replay(
        &self,
        grant: &ConnectionGrant,
        namespace: &str,
        operation_key: &str,
        digest: &str,
    ) -> Result<Option<PublishOutput>, ContractError> {
        let found = self.receipts.iter().find(|r| {
            r.workspace_id == grant.workspace_id
                && r.thread_id == grant.thread_id
                && r.principal == grant.principal
                && r.namespace == namespace
                && r.operation_key == operation_key
        });
        let Some(rec) = found else {
            return Ok(None);
        };
        if rec.digest != digest {
            return Err(ContractError::fatal(ErrorCode::Conflict));
        }
        if let Some(entry) = self.find_entry(&grant.workspace_id, &grant.thread_id, &rec.reference)
            && entry.lifecycle == Lifecycle::Deleted
        {
            return Err(ContractError::fatal(ErrorCode::Gone));
        }
        Ok(Some(PublishOutput {
            reference: rec.reference.clone(),
            committed_revision: rec.committed_revision,
            replayed: true,
        }))
    }

    fn check_recent_duplicate(
        &self,
        grant: &ConnectionGrant,
        operation_key: &str,
        digest: &str,
    ) -> Result<(), ContractError> {
        let has_dup = self.receipts.iter().any(|r| {
            r.workspace_id == grant.workspace_id
                && r.thread_id == grant.thread_id
                && r.principal == grant.principal
                && r.digest == digest
                && r.operation_key != operation_key
                && self.now_ms.saturating_sub(r.created_ms) <= DUPLICATE_WINDOW_MS
        });
        if has_dup {
            return Err(ContractError::fatal(ErrorCode::PossibleDuplicate));
        }
        Ok(())
    }

    fn validate_parents(
        &self,
        grant: &ConnectionGrant,
        parents: Option<&[ContextRef]>,
    ) -> Result<(), ContractError> {
        for parent_ref in parents.unwrap_or(&[]) {
            let found = self
                .find_entry(&grant.workspace_id, &grant.thread_id, parent_ref)
                .filter(|e| entry_visible_to(grant, e));
            let Some(parent) = found else {
                return Err(ContractError::fatal(ErrorCode::NotFound));
            };
            match parent.lifecycle {
                Lifecycle::Effective => {}
                Lifecycle::Deleted => return Err(ContractError::fatal(ErrorCode::Gone)),
                Lifecycle::Superseded => {
                    return Err(ContractError::retryable(ErrorCode::StaleVersion));
                }
            }
        }
        Ok(())
    }

    fn prepare_supersede(
        &mut self,
        grant: &ConnectionGrant,
        supersedes: Option<&ContextRef>,
    ) -> Result<(String, u32), ContractError> {
        let Some(target) = supersedes else {
            return Ok((self.next_entity_id("ser"), 1));
        };
        let entry = self
            .entries
            .iter_mut()
            .find(|e| {
                e.workspace_id == grant.workspace_id
                    && e.thread_id == grant.thread_id
                    && e.reference == *target
            })
            .ok_or_else(|| ContractError::fatal(ErrorCode::NotFound))?;
        if entry.lifecycle != Lifecycle::Effective {
            return Err(ContractError::retryable(ErrorCode::StaleVersion));
        }
        entry.lifecycle = Lifecycle::Superseded;
        Ok((entry.series.clone(), entry.reference.version + 1))
    }

    fn check_quota(&self, workspace_id: &str, add_bytes: usize) -> Result<(), ContractError> {
        let ws = self
            .workspaces
            .get(workspace_id)
            .ok_or_else(|| ContractError::fatal(ErrorCode::Denied))?;
        if ws.used_bytes + add_bytes > ws.quota_bytes {
            return Err(ContractError::fatal(ErrorCode::Quota));
        }
        Ok(())
    }

    fn commit_entry(
        &mut self,
        grant: &ConnectionGrant,
        req: &PublishRequest,
        series: String,
        version: u32,
        rev: u64,
        payload_bytes: usize,
    ) -> ContextRef {
        if let Some(ws) = self.workspaces.get_mut(&grant.workspace_id) {
            ws.used_bytes += payload_bytes;
        }
        let id = req
            .supersedes
            .as_ref()
            .map(|r| r.id.clone())
            .unwrap_or_else(|| self.next_entity_id("e"));
        let reference = ContextRef { id, version };
        self.entries.push(StoredEntry {
            workspace_id: grant.workspace_id.clone(),
            thread_id: grant.thread_id.clone(),
            series,
            reference: reference.clone(),
            kind: req.kind,
            title: req.title.clone(),
            summary: req.summary.clone(),
            tags: req.tags.clone().unwrap_or_default(),
            task_id: req.task_id.clone(),
            author: grant.author_label.clone(),
            provider: grant.provider.clone(),
            source: EntrySource::Tool,
            created_revision: rev,
            changed_revision: rev,
            deleted_revision: None,
            created_ms: self.now_ms,
            lifecycle: Lifecycle::Effective,
            freshness: Freshness::Valid,
            verification_status: VerificationStatus::Reported,
            parent_refs: req.parents.clone().unwrap_or_default(),
            supersedes: req.supersedes.clone(),
            body: Some(req.body.clone()),
            details: req.details.clone(),
            allowed_principals: None,
        });
        reference
    }
}

fn validate_publish_payload(req: &PublishRequest) -> Result<(), ContractError> {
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

fn compute_publish_digest(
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
