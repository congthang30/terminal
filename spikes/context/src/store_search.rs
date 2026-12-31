use serde_json::Value;

use crate::digest::canonical_json_digest;
use crate::store::{CursorToken, OracleStore, SearchOutput, SearchQuery, StoredEntry};
use crate::types::{
    CURSOR_TTL_MS, ConnectionGrant, ContextRef, ContractError, DEFAULT_SEARCH_LIMIT, EntryMeta,
    ErrorCode, Freshness, Lifecycle, MAX_SEARCH_LIMIT, ProofLevel, Resolution,
};

impl OracleStore {
    pub fn search(
        &mut self,
        connection_id: &str,
        req: &SearchQuery,
    ) -> Result<SearchOutput, ContractError> {
        let grant = self.active_grant(connection_id)?;
        if !grant.can_read_list {
            return Err(ContractError::fatal(ErrorCode::Denied));
        }
        let watermark = self.workspace_revision(&grant.workspace_id)?;
        let filter_digest = search_filter_digest(req)?;
        let offset = self.resolve_search_offset(&grant, watermark, &filter_digest, req)?;
        let matched = self.collect_visible_matches(&grant, req);
        let resolution = classify_resolution(req, &matched);
        let limit = req
            .limit
            .unwrap_or(DEFAULT_SEARCH_LIMIT)
            .clamp(1, MAX_SEARCH_LIMIT);
        let slice_end = (offset + limit).min(matched.len());
        let page = if offset < matched.len() {
            matched[offset..slice_end].to_vec()
        } else {
            Vec::new()
        };
        let next = if slice_end < matched.len() {
            Some(self.mint_cursor(&grant, watermark, slice_end, filter_digest, None)?)
        } else {
            None
        };
        Ok(SearchOutput {
            resolution,
            items: page,
            watermark,
            next,
        })
    }

    pub(crate) fn workspace_revision(&self, workspace_id: &str) -> Result<u64, ContractError> {
        self.workspaces
            .get(workspace_id)
            .map(|ws| ws.current_revision)
            .ok_or_else(|| ContractError::fatal(ErrorCode::Denied))
    }

    pub(crate) fn mint_cursor(
        &mut self,
        grant: &ConnectionGrant,
        watermark: u64,
        offset: usize,
        filter_digest: String,
        reference: Option<ContextRef>,
    ) -> Result<String, ContractError> {
        self.prune_expired_cursors();
        let (store_epoch, policy_epoch) = self
            .workspaces
            .get(&grant.workspace_id)
            .map(|ws| (ws.store_epoch.clone(), ws.policy_epoch))
            .ok_or_else(|| ContractError::fatal(ErrorCode::Denied))?;
        let expires_ms = self.now_ms().saturating_add(CURSOR_TTL_MS);
        let id = self.next_entity_id("cur");
        self.cursors.insert(
            id.clone(),
            CursorToken {
                workspace_id: grant.workspace_id.clone(),
                store_epoch,
                policy_epoch,
                binding_epoch: grant.binding_epoch,
                principal: grant.principal.clone(),
                thread_id: grant.thread_id.clone(),
                watermark,
                offset,
                filter_digest,
                reference,
                expires_ms,
            },
        );
        Ok(id)
    }

    pub(crate) fn to_meta(
        &self,
        grant: &ConnectionGrant,
        entry: &StoredEntry,
        freshness: Freshness,
    ) -> EntryMeta {
        let related_files = grant.can_read_metadata.then(|| {
            entry
                .details
                .as_ref()
                .and_then(|d| d.changes.as_ref())
                .map(|c| c.iter().take(5).map(|f| f.file.clone()).collect::<Vec<_>>())
        });
        let visible_parents = self.visible_parent_refs(grant, entry);
        EntryMeta {
            reference: entry.reference.clone(),
            kind: entry.kind,
            title: grant
                .can_read_metadata
                .then(|| entry.title.clone())
                .flatten(),
            summary: grant
                .can_read_metadata
                .then(|| entry.summary.clone())
                .flatten(),
            tags: (grant.can_read_metadata && !entry.tags.is_empty()).then(|| entry.tags.clone()),
            task_id: grant
                .can_read_metadata
                .then(|| entry.task_id.clone())
                .flatten(),
            author: entry.author.clone(),
            provider: entry.provider.clone(),
            source: entry.source,
            created_revision: entry.created_revision,
            created_ms: entry.created_ms,
            estimated_tokens: entry.body.as_ref().map(|b| (b.len() / 4) as u32),
            parent_refs: visible_parents,
            supersedes: grant
                .can_read_metadata
                .then(|| entry.supersedes.clone())
                .flatten(),
            related_files: related_files.flatten().filter(|v| !v.is_empty()),
            verification_status: entry.verification_status,
            freshness,
        }
    }

    fn visible_parent_refs(
        &self,
        grant: &ConnectionGrant,
        entry: &StoredEntry,
    ) -> Option<Vec<ContextRef>> {
        if !grant.can_read_metadata || entry.parent_refs.is_empty() {
            return None;
        }
        let refs: Vec<ContextRef> = entry
            .parent_refs
            .iter()
            .filter(|r| {
                self.find_entry(&grant.workspace_id, &grant.thread_id, r)
                    .is_some_and(|p| entry_visible_to(grant, p))
            })
            .cloned()
            .collect();
        (!refs.is_empty()).then_some(refs)
    }

    fn resolve_search_offset(
        &self,
        grant: &ConnectionGrant,
        watermark: u64,
        filter_digest: &str,
        req: &SearchQuery,
    ) -> Result<usize, ContractError> {
        let Some(cursor_id) = &req.cursor else {
            return Ok(0);
        };
        let tok = self
            .cursors
            .get(cursor_id)
            .ok_or_else(|| ContractError::retryable(ErrorCode::StaleCursor))?;
        if !self.cursor_scope_matches(tok, grant, watermark) || tok.filter_digest != filter_digest {
            return Err(ContractError::retryable(ErrorCode::StaleCursor));
        }
        Ok(tok.offset)
    }

    pub(crate) fn cursor_scope_matches(
        &self,
        tok: &CursorToken,
        grant: &ConnectionGrant,
        watermark: u64,
    ) -> bool {
        let Some(ws) = self.workspaces.get(&grant.workspace_id) else {
            return false;
        };
        tok.workspace_id == grant.workspace_id
            && tok.store_epoch == ws.store_epoch
            && tok.policy_epoch == ws.policy_epoch
            && tok.binding_epoch == grant.binding_epoch
            && tok.principal == grant.principal
            && tok.thread_id == grant.thread_id
            && tok.watermark == watermark
            && self.now_ms() <= tok.expires_ms
    }

    fn collect_visible_matches(
        &self,
        grant: &ConnectionGrant,
        req: &SearchQuery,
    ) -> Vec<EntryMeta> {
        let mut out: Vec<EntryMeta> = self
            .entries
            .iter()
            .filter(|e| e.workspace_id == grant.workspace_id && e.thread_id == grant.thread_id)
            .filter(|e| e.lifecycle == Lifecycle::Effective)
            .filter(|e| entry_visible_to(grant, e))
            .filter(|e| matches_query(e, req))
            .map(|e| self.to_meta(grant, e, self.evaluate_freshness(e)))
            .collect();
        out.sort_by(|a, b| {
            b.created_revision
                .cmp(&a.created_revision)
                .then_with(|| a.reference.id.cmp(&b.reference.id))
        });
        out
    }
}

pub(crate) fn entry_visible_to(grant: &ConnectionGrant, entry: &StoredEntry) -> bool {
    if grant.proof_level == ProofLevel::SingleDocUnverified {
        return grant.single_doc_ref.as_ref() == Some(&entry.reference);
    }
    match &entry.allowed_principals {
        Some(allowed) => allowed.contains(&grant.principal),
        None => true,
    }
}

fn matches_query(entry: &StoredEntry, req: &SearchQuery) -> bool {
    if req.kind.is_some_and(|k| entry.kind != k) {
        return false;
    }
    if let Some(prov) = &req.provider
        && entry.provider.as_deref() != Some(prov.as_str())
    {
        return false;
    }
    if let Some(tid) = &req.task_id
        && entry.task_id.as_deref() != Some(tid.as_str())
    {
        return false;
    }
    if let Some(rel) = &req.related_to
        && !entry.parent_refs.contains(rel)
    {
        return false;
    }
    match &req.query {
        Some(q) => text_matches(entry, &q.to_lowercase()),
        None => true,
    }
}

fn text_matches(entry: &StoredEntry, needle: &str) -> bool {
    let in_title = entry
        .title
        .as_deref()
        .is_some_and(|t| t.to_lowercase().contains(needle));
    let in_summary = entry
        .summary
        .as_deref()
        .is_some_and(|s| s.to_lowercase().contains(needle));
    let in_tags = entry.tags.iter().any(|t| t.to_lowercase().contains(needle));
    in_title || in_summary || in_tags
}

fn classify_resolution(req: &SearchQuery, items: &[EntryMeta]) -> Resolution {
    let is_empty_query = req.kind.is_none()
        && req.provider.is_none()
        && req.query.is_none()
        && req.related_to.is_none()
        && req.task_id.is_none();
    if items.is_empty() {
        return Resolution::Empty;
    }
    if is_empty_query {
        return Resolution::List;
    }
    let valid = items
        .iter()
        .filter(|i| i.freshness == Freshness::Valid)
        .count();
    if items.len() == 1 && valid == 1 {
        Resolution::Unique
    } else {
        Resolution::Ambiguous
    }
}

fn search_filter_digest(req: &SearchQuery) -> Result<String, ContractError> {
    let val: Value =
        serde_json::to_value(req).map_err(|_| ContractError::fatal(ErrorCode::Invalid))?;
    canonical_json_digest(&val).map_err(|_| ContractError::fatal(ErrorCode::Invalid))
}
