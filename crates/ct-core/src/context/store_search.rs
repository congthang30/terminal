use serde::{Deserialize, Serialize};

use crate::context::cursor::{decode_search_cursor, make_search_cursor};
use crate::context::entry::{
    EntryKind, EntryMeta, EntryRef, EntrySource, Freshness, SearchResolution, StoredEntryMetadata,
    VerificationStatus,
};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{EntryId, ProviderId, ThreadId};
use crate::context::policy::{Actor, GrantBinding, is_visible_to_actor};
use crate::context::resolve::evaluate_entry_freshness;
use crate::context::store::ContextStore;
use crate::context::store_grants::verify_actor_scope;
use crate::context::store_read_row::load_visible_links;
use crate::context::store_search_rank::{
    classify_resolution, compute_rank_score, matches_search_filters, take_budgeted_page,
};

pub const DEFAULT_SEARCH_LIMIT: usize = 5;
pub const MAX_SEARCH_LIMIT: usize = 20;
pub const MAX_SEARCH_RESPONSE_BYTES: usize = 8 * 1024;

#[derive(Debug, Clone, Default)]
pub struct SearchInput {
    pub thread_id: Option<ThreadId>,
    pub kind: Option<EntryKind>,
    pub provider: Option<ProviderId>,
    pub query: Option<String>,
    pub related_to: Option<EntryRef>,
    pub task_id: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchOutput {
    pub resolution: SearchResolution,
    pub items: Vec<EntryMeta>,
    pub watermark: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

impl ContextStore {
    pub fn search(
        &self,
        actor: &Actor,
        thread_id: &ThreadId,
        input: SearchInput,
    ) -> Result<SearchOutput, ContextError> {
        let limit = validate_search_limit(input.limit)?;
        let now_ms = self.now_ms();
        let (ws, grant) = verify_actor_scope(&self.conn, actor, thread_id, now_ms, false)?;
        if let Some(ref g) = grant
            && !g.scope.can_read_list
        {
            return Err(ContextError::denied("grant lacks read:list capability"));
        }
        let binding_epoch = grant.as_ref().map_or(0, |g| g.binding_epoch);
        let offset = decode_search_cursor(
            input.cursor.as_deref(),
            &ws,
            binding_epoch,
            actor.principal(),
            thread_id,
            now_ms,
        )?;
        let candidates =
            self.collect_authorized_candidates(actor, thread_id, grant.as_ref(), &input)?;
        let is_empty_filter = input.kind.is_none()
            && input.provider.is_none()
            && input
                .query
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty()
            && input.related_to.is_none()
            && input.task_id.is_none();
        let resolution = classify_resolution(&candidates, is_empty_filter);
        let (page, has_more) = take_budgeted_page(&candidates, offset, limit);
        let next = if has_more {
            Some(make_search_cursor(
                &ws,
                binding_epoch,
                actor.principal(),
                thread_id,
                offset + page.len(),
                now_ms,
            )?)
        } else {
            None
        };
        Ok(SearchOutput {
            resolution,
            items: page,
            watermark: ws.current_revision,
            next,
        })
    }

    fn collect_authorized_candidates(
        &self,
        actor: &Actor,
        thread_id: &ThreadId,
        grant: Option<&GrantBinding>,
        input: &SearchInput,
    ) -> Result<Vec<EntryMeta>, ContextError> {
        let can_read_meta = grant.is_none_or(|g| g.scope.can_read_metadata);
        let single_doc = grant.and_then(|g| g.scope.single_doc_ref.as_ref());
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id,version,author,source,kind,body,metadata,created_ms,created_revision,
                        freshness,verification_status
                 FROM entry
                 WHERE thread_id=?1 AND lifecycle='effective'
                 ORDER BY created_revision DESC, id ASC",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![thread_id.as_str()], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i32>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                ))
            })
            .map_err(map_sqlite_error)?;

        let mut scored: Vec<(i32, i64, EntryMeta)> = Vec::new();
        for item in rows {
            let row = item.map_err(map_sqlite_error)?;
            let entry_id = EntryId::parse(row.0)?;
            let entry_ref = EntryRef {
                id: entry_id.clone(),
                version: row.1,
            };
            if let Some(pinned) = single_doc
                && pinned != &entry_ref
            {
                continue;
            }
            let meta: StoredEntryMetadata = serde_json::from_str(&row.6)
                .map_err(|_| ContextError::incompatible("corrupt metadata"))?;
            if !is_visible_to_actor(meta.audience_principals.as_deref(), actor) {
                continue;
            }
            let kind = EntryKind::parse_str(&row.4)?;
            let parent_refs =
                load_visible_links(&self.conn, thread_id, &entry_id, "depends", actor)?;
            if !matches_search_filters(input, kind, &meta, &row.5, &parent_refs) {
                continue;
            }
            let freshness = evaluate_entry_freshness(
                &self.conn,
                thread_id.as_str(),
                entry_id.as_str(),
                kind,
                Freshness::parse_str(&row.9)?,
                actor,
            )?;
            let supersedes =
                load_visible_links(&self.conn, thread_id, &entry_id, "supersedes", actor)?
                    .into_iter()
                    .next();
            let score = compute_rank_score(input, &parent_refs, &meta, freshness);
            let fallback = format!("{} · {}", kind.as_str(), row.2);
            let out_meta = EntryMeta {
                entry_ref,
                kind,
                title: can_read_meta.then(|| meta.title.clone().unwrap_or(fallback)),
                summary: can_read_meta.then(|| meta.summary.clone()).flatten(),
                tags: (can_read_meta && !meta.tags.is_empty()).then(|| meta.tags.clone()),
                task_id: can_read_meta.then(|| meta.task_id.clone()).flatten(),
                author: row.2,
                provider: meta.provider.clone(),
                source: EntrySource::parse_str(&row.3)?,
                created_revision: row.8,
                created_ms: row.7,
                estimated_tokens: Some(meta.estimated_tokens),
                parent_refs: (can_read_meta && !parent_refs.is_empty()).then_some(parent_refs),
                supersedes: can_read_meta.then_some(supersedes).flatten(),
                related_files: (can_read_meta && !meta.related_files.is_empty())
                    .then(|| meta.related_files.clone()),
                verification_status: VerificationStatus::parse_str(&row.10)?,
                freshness,
            };
            scored.push((score, row.8, out_meta));
        }
        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
        Ok(scored.into_iter().map(|(_, _, m)| m).collect())
    }
}

fn validate_search_limit(limit: Option<usize>) -> Result<usize, ContextError> {
    let val = limit.unwrap_or(DEFAULT_SEARCH_LIMIT);
    if !(1..=MAX_SEARCH_LIMIT).contains(&val) {
        return Err(ContextError::invalid("limit must be between 1 and 20"));
    }
    Ok(val)
}
