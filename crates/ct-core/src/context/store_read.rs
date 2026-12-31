use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};

use crate::context::cursor::{decode_read_cursor, make_read_cursor, slice_utf8_page};
use crate::context::entry::{EntryDetails, EntryMeta, EntryRef, Freshness, Lifecycle};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::ThreadId;
use crate::context::policy::{Actor, GrantBinding};
use crate::context::resolve::evaluate_entry_freshness;
use crate::context::store::{ContextStore, WorkspaceState};
use crate::context::store_grants::{consume_single_doc_grant_tx, verify_actor_scope};
use crate::context::store_read_row::{
    LoadedEntryRow, build_entry_meta, load_entry_for_read, load_visible_links,
};

pub const DEFAULT_READ_BYTES: usize = 4096;
pub const MIN_READ_BYTES: usize = 128;
pub const MAX_READ_BYTES: usize = 8192;

#[derive(Debug, Clone)]
pub struct ReadInput {
    pub thread_id: ThreadId,
    pub entry_ref: EntryRef,
    pub bytes: Option<usize>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadOutput {
    pub meta: EntryMeta,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<EntryDetails>,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

impl ContextStore {
    pub fn read_actionable(
        &mut self,
        actor: &Actor,
        input: ReadInput,
    ) -> Result<ReadOutput, ContextError> {
        self.read_impl(actor, input, false)
    }

    pub fn read_historical(
        &mut self,
        actor: &Actor,
        input: ReadInput,
    ) -> Result<ReadOutput, ContextError> {
        self.read_impl(actor, input, true)
    }

    fn read_impl(
        &mut self,
        actor: &Actor,
        input: ReadInput,
        allow_historical: bool,
    ) -> Result<ReadOutput, ContextError> {
        let max_bytes = validate_read_bytes(input.bytes)?;
        let now_ms = self.now_ms();
        // Bound agents may hold single-doc grants that write on consume; use IMMEDIATE to avoid
        // SQLITE_BUSY_SNAPSHOT during DEFERRED -> WRITE upgrade in WAL mode.
        let behavior = if actor.is_human() {
            TransactionBehavior::Deferred
        } else {
            TransactionBehavior::Immediate
        };
        let tx = self
            .conn
            .transaction_with_behavior(behavior)
            .map_err(map_sqlite_error)?;
        let (ws, grant) = verify_actor_scope(&tx, actor, &input.thread_id, now_ms, false)?;
        let is_single_doc = check_read_grant(grant.as_ref(), &input.entry_ref)?;
        let binding_epoch = grant.as_ref().map_or(0, |g| g.binding_epoch);
        let offset = decode_read_cursor(
            input.cursor.as_deref(),
            &ws,
            binding_epoch,
            actor.principal(),
            &input.thread_id,
            &input.entry_ref,
            now_ms,
        )?;
        let row = load_entry_for_read(&tx, &input.thread_id, &input.entry_ref, actor)?;
        let fresh = evaluate_entry_freshness(
            &tx,
            input.thread_id.as_str(),
            input.entry_ref.id.as_str(),
            row.kind,
            row.stored_freshness,
            actor,
        )?;
        if !allow_historical && (row.lifecycle != Lifecycle::Effective || fresh == Freshness::Stale)
        {
            return Err(ContextError::stale_version(
                "entry is superseded, deleted, or stale",
            ));
        }
        finish_read_tx(
            tx,
            &ws,
            grant.as_ref(),
            actor,
            &input.thread_id,
            row,
            fresh,
            offset,
            max_bytes,
            now_ms,
            is_single_doc,
        )
    }
}

#[allow(
    clippy::too_many_arguments,
    reason = "completes read response formatting, cursor encoding, and single-doc consumption"
)]
fn finish_read_tx(
    tx: rusqlite::Transaction<'_>,
    ws: &WorkspaceState,
    grant: Option<&GrantBinding>,
    actor: &Actor,
    thread_id: &ThreadId,
    row: LoadedEntryRow,
    freshness: Freshness,
    offset: usize,
    max_bytes: usize,
    now_ms: i64,
    is_single_doc: bool,
) -> Result<ReadOutput, ContextError> {
    let (slice, next_offset) = slice_utf8_page(&row.body, offset, max_bytes)?;
    let truncated = next_offset.is_some();
    let next = match next_offset {
        Some(next_off) => Some(make_read_cursor(
            ws,
            grant.map_or(0, |g| g.binding_epoch),
            actor.principal(),
            thread_id,
            &row.entry_ref,
            next_off,
            now_ms,
        )?),
        None => None,
    };
    let can_read_meta = grant.is_none_or(|g| g.scope.can_read_metadata);
    let details = if offset == 0 && can_read_meta {
        row.meta.details.clone()
    } else {
        None
    };
    let parent_refs = load_visible_links(&tx, thread_id, &row.entry_ref.id, "depends", actor)?;
    let supersedes = load_visible_links(&tx, thread_id, &row.entry_ref.id, "supersedes", actor)?
        .into_iter()
        .next();
    let meta = build_entry_meta(&row, freshness, can_read_meta, parent_refs, supersedes);
    if is_single_doc
        && !truncated
        && let Some(g) = grant
    {
        consume_single_doc_grant_tx(&tx, g)?;
    }
    tx.commit().map_err(map_sqlite_error)?;
    Ok(ReadOutput {
        meta,
        body: slice.to_string(),
        details,
        truncated,
        next,
    })
}

fn validate_read_bytes(bytes: Option<usize>) -> Result<usize, ContextError> {
    let val = bytes.unwrap_or(DEFAULT_READ_BYTES);
    if !(MIN_READ_BYTES..=MAX_READ_BYTES).contains(&val) {
        return Err(ContextError::invalid("bytes must be between 128 and 8192"));
    }
    Ok(val)
}

fn check_read_grant(
    grant: Option<&GrantBinding>,
    entry_ref: &EntryRef,
) -> Result<bool, ContextError> {
    let Some(g) = grant else {
        return Ok(false);
    };
    if !g.scope.allows_read_ref(entry_ref) {
        return Err(ContextError::denied(
            "grant does not permit reading this entry",
        ));
    }
    Ok(g.scope.single_doc_ref.is_some())
}
