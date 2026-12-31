use std::collections::HashSet;

use crate::safety::slice_utf8_page;
use crate::store::{OracleStore, ReadOutput, ReadRequest, StoredEntry};
use crate::store_search::entry_visible_to;
use crate::types::{
    ConnectionGrant, ContextKind, ContextRef, ContractError, DEFAULT_READ_BYTES, ErrorCode,
    Freshness, Lifecycle, MAX_READ_BYTES, MIN_READ_BYTES, ProofLevel,
};

const MAX_FRESHNESS_DEPTH: usize = 6;
const MAX_FRESHNESS_NODES: usize = 64;

impl OracleStore {
    pub fn read(
        &mut self,
        connection_id: &str,
        req: &ReadRequest,
    ) -> Result<ReadOutput, ContractError> {
        self.read_with_mode(connection_id, req, false)
    }

    pub fn read_historical(
        &mut self,
        connection_id: &str,
        req: &ReadRequest,
    ) -> Result<ReadOutput, ContractError> {
        self.read_with_mode(connection_id, req, true)
    }

    fn read_with_mode(
        &mut self,
        connection_id: &str,
        req: &ReadRequest,
        allow_historical: bool,
    ) -> Result<ReadOutput, ContractError> {
        let grant = self.active_grant(connection_id)?;
        check_read_permission(&grant, req)?;
        let watermark = self.workspace_revision(&grant.workspace_id)?;
        let offset = self.resolve_read_offset(&grant, watermark, req)?;
        let entry = self
            .find_entry(&grant.workspace_id, &grant.thread_id, &req.reference)
            .filter(|e| entry_visible_to(&grant, e))
            .ok_or_else(|| ContractError::fatal(ErrorCode::NotFound))?
            .clone();
        check_readable_lifecycle(entry.lifecycle, allow_historical)?;
        let freshness = self.evaluate_freshness(&entry);
        if !allow_historical && freshness == Freshness::Stale {
            return Err(ContractError::retryable(ErrorCode::StaleVersion));
        }
        let body_full = entry
            .body
            .as_deref()
            .ok_or_else(|| ContractError::fatal(ErrorCode::Gone))?;
        let max_bytes = req
            .bytes
            .unwrap_or(DEFAULT_READ_BYTES)
            .clamp(MIN_READ_BYTES, MAX_READ_BYTES);
        let (chunk, next_offset) = slice_utf8_page(body_full, offset, max_bytes);
        let next = match next_offset {
            Some(off) => Some(self.mint_cursor(
                &grant,
                watermark,
                off,
                String::new(),
                Some(req.reference.clone()),
            )?),
            None => None,
        };
        self.consume_single_doc_if_needed(connection_id, &grant);
        let meta = self.to_meta(&grant, &entry, freshness);
        Ok(ReadOutput {
            meta,
            body: chunk.to_string(),
            details: (offset == 0).then(|| entry.details.clone()).flatten(),
            truncated: next.is_some(),
            next,
        })
    }

    pub fn evaluate_freshness(&self, entry: &StoredEntry) -> Freshness {
        if entry.freshness == Freshness::Stale {
            return Freshness::Stale;
        }
        let mut visited = HashSet::new();
        let mut stack: Vec<(ContextRef, usize)> =
            entry.parent_refs.iter().cloned().map(|r| (r, 1)).collect();
        while let Some((parent_ref, depth)) = stack.pop() {
            if depth > MAX_FRESHNESS_DEPTH || visited.len() >= MAX_FRESHNESS_NODES {
                return Freshness::Potential;
            }
            if !visited.insert(parent_ref.clone()) {
                continue;
            }
            let Some(parent) = self.find_entry(&entry.workspace_id, &entry.thread_id, &parent_ref)
            else {
                return Freshness::Potential;
            };
            if parent.lifecycle != Lifecycle::Effective {
                return if depth == 1 && entry.kind == ContextKind::Review {
                    Freshness::Stale
                } else {
                    Freshness::Potential
                };
            }
            for grand in &parent.parent_refs {
                stack.push((grand.clone(), depth + 1));
            }
        }
        entry.freshness
    }

    pub fn find_entry(
        &self,
        workspace_id: &str,
        thread_id: &str,
        reference: &ContextRef,
    ) -> Option<&StoredEntry> {
        self.entries.iter().find(|e| {
            e.workspace_id == workspace_id && e.thread_id == thread_id && e.reference == *reference
        })
    }

    fn resolve_read_offset(
        &self,
        grant: &ConnectionGrant,
        watermark: u64,
        req: &ReadRequest,
    ) -> Result<usize, ContractError> {
        let Some(cursor_id) = &req.cursor else {
            return Ok(0);
        };
        let tok = self
            .cursors
            .get(cursor_id)
            .ok_or_else(|| ContractError::retryable(ErrorCode::StaleCursor))?;
        let matches = self.cursor_scope_matches(tok, grant, watermark)
            && tok.reference.as_ref() == Some(&req.reference);
        if !matches {
            return Err(ContractError::retryable(ErrorCode::StaleCursor));
        }
        Ok(tok.offset)
    }

    fn consume_single_doc_if_needed(&mut self, connection_id: &str, grant: &ConnectionGrant) {
        if grant.proof_level == ProofLevel::SingleDocUnverified
            && let Some(slot) = self.grants.get_mut(connection_id)
        {
            slot.single_doc_consumed = true;
        }
    }
}

fn check_read_permission(grant: &ConnectionGrant, req: &ReadRequest) -> Result<(), ContractError> {
    if !grant.can_read_body {
        return Err(ContractError::fatal(ErrorCode::Denied));
    }
    if grant.proof_level == ProofLevel::SingleDocUnverified
        && (grant.single_doc_consumed || grant.single_doc_ref.as_ref() != Some(&req.reference))
    {
        return Err(ContractError::fatal(ErrorCode::Denied));
    }
    Ok(())
}

fn check_readable_lifecycle(
    lifecycle: Lifecycle,
    allow_historical: bool,
) -> Result<(), ContractError> {
    match lifecycle {
        Lifecycle::Effective => Ok(()),
        Lifecycle::Deleted => Err(ContractError::fatal(ErrorCode::Gone)),
        Lifecycle::Superseded if allow_historical => Ok(()),
        Lifecycle::Superseded => Err(ContractError::retryable(ErrorCode::StaleVersion)),
    }
}
