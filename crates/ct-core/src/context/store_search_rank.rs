use crate::context::entry::{
    EntryKind, EntryMeta, EntryRef, Freshness, SearchResolution, StoredEntryMetadata,
};
use crate::context::error::ContextError;
use crate::context::policy::GrantBinding;
use crate::context::search_norm::fold_vietnamese_search;
use crate::context::store_search::{
    DEFAULT_SEARCH_LIMIT, MAX_SEARCH_LIMIT, MAX_SEARCH_RESPONSE_BYTES, SearchInput,
};

pub(crate) fn validate_search_limit(limit: Option<usize>) -> Result<usize, ContextError> {
    let val = limit.unwrap_or(DEFAULT_SEARCH_LIMIT);
    if !(1..=MAX_SEARCH_LIMIT).contains(&val) {
        return Err(ContextError::invalid("limit must be between 1 and 20"));
    }
    Ok(val)
}

pub(crate) fn check_search_capabilities(
    grant: &GrantBinding,
    input: &SearchInput,
) -> Result<(), ContextError> {
    if !grant.scope.can_read_list {
        return Err(ContextError::denied("grant lacks read:list capability"));
    }
    if input.query.as_deref().is_some_and(|q| !q.trim().is_empty()) && !grant.scope.can_read_body {
        return Err(ContextError::denied(
            "grant lacks read:body capability for text query",
        ));
    }
    if (input.task_id.is_some() || input.related_to.is_some()) && !grant.scope.can_read_metadata {
        return Err(ContextError::denied(
            "grant lacks read:metadata capability for metadata filter",
        ));
    }
    Ok(())
}

pub(crate) fn matches_search_filters(
    input: &SearchInput,
    kind: EntryKind,
    meta: &StoredEntryMetadata,
    body: &str,
    parent_refs: &[EntryRef],
    already_fts_matched: bool,
) -> bool {
    if let Some(expected_kind) = input.kind
        && kind != expected_kind
    {
        return false;
    }
    if input.provider_unknown_only && meta.provider.is_some() {
        return false;
    }
    if let Some(ref expected_provider) = input.provider
        && meta.provider.as_ref() != Some(expected_provider)
    {
        return false;
    }
    if let Some(ref expected_task) = input.task_id
        && meta.task_id.as_deref() != Some(expected_task.as_str())
    {
        return false;
    }
    if let Some(ref rel) = input.related_to
        && !parent_refs.contains(rel)
    {
        return false;
    }
    if !already_fts_matched && let Some(ref q) = input.query {
        let needle = fold_vietnamese_search(q.trim());
        if !needle.is_empty() && !matches_lexical_query(&needle, meta, body) {
            return false;
        }
    }
    true
}

fn matches_lexical_query(needle: &str, meta: &StoredEntryMetadata, body: &str) -> bool {
    let haystacks = [
        meta.title.as_deref().unwrap_or(""),
        meta.summary.as_deref().unwrap_or(""),
        body,
    ];
    if haystacks
        .iter()
        .any(|h| fold_vietnamese_search(h).contains(needle))
    {
        return true;
    }
    meta.tags
        .iter()
        .any(|t| fold_vietnamese_search(t).contains(needle))
        || meta
            .related_files
            .iter()
            .any(|f| fold_vietnamese_search(f).contains(needle))
}

pub(crate) fn compute_rank_score(
    input: &SearchInput,
    parent_refs: &[EntryRef],
    meta: &StoredEntryMetadata,
    freshness: Freshness,
) -> i32 {
    let mut score = match freshness {
        Freshness::Valid => 100,
        Freshness::Potential => 50,
        Freshness::Stale => 0,
    };
    if let Some(ref rel) = input.related_to
        && parent_refs.contains(rel)
    {
        score += 40;
    }
    if input.task_id.is_some() && meta.task_id == input.task_id {
        score += 30;
    }
    if let Some(ref q) = input.query {
        let needle = fold_vietnamese_search(q.trim());
        if !needle.is_empty()
            && meta
                .title
                .as_deref()
                .is_some_and(|t| fold_vietnamese_search(t).contains(&needle))
        {
            score += 20;
        }
    }
    score
}

pub(crate) fn classify_resolution(
    candidates: &[EntryMeta],
    is_empty_filter: bool,
) -> SearchResolution {
    if candidates.is_empty() {
        return SearchResolution::Empty;
    }
    if is_empty_filter {
        return SearchResolution::List;
    }
    let valid_count = candidates
        .iter()
        .filter(|c| c.freshness == Freshness::Valid)
        .count();
    if candidates.len() == 1 && valid_count == 1 {
        SearchResolution::Unique
    } else {
        SearchResolution::Ambiguous
    }
}

pub(crate) fn take_budgeted_page(
    candidates: &[EntryMeta],
    offset: usize,
    limit: usize,
) -> (Vec<EntryMeta>, bool) {
    if offset >= candidates.len() {
        return (Vec::new(), false);
    }
    let mut out = Vec::new();
    let mut used_bytes = 64usize;
    for item in candidates.iter().skip(offset).take(limit) {
        let item_bytes = serde_json::to_vec(item).map_or(256, |v| v.len());
        if !out.is_empty() && used_bytes + item_bytes > MAX_SEARCH_RESPONSE_BYTES {
            break;
        }
        used_bytes += item_bytes;
        out.push(item.clone());
    }
    let has_more = offset + out.len() < candidates.len();
    (out, has_more)
}

pub(crate) struct ReadSnapshotGuard<'a> {
    conn: &'a rusqlite::Connection,
    started: bool,
}

impl<'a> ReadSnapshotGuard<'a> {
    pub(crate) fn enter(conn: &'a rusqlite::Connection) -> Result<Self, ContextError> {
        if conn.is_autocommit() {
            conn.execute_batch("BEGIN DEFERRED")
                .map_err(crate::context::error::map_sqlite_error)?;
            Ok(Self {
                conn,
                started: true,
            })
        } else {
            Ok(Self {
                conn,
                started: false,
            })
        }
    }
}

impl Drop for ReadSnapshotGuard<'_> {
    fn drop(&mut self) {
        if self.started
            && !self.conn.is_autocommit()
            && let Err(err) = self.conn.execute_batch("ROLLBACK")
        {
            tracing::debug!(error = %err, "read snapshot rollback failed");
        }
    }
}
