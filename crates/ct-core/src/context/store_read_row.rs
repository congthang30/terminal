use rusqlite::Connection;

use crate::context::entry::{
    EntryKind, EntryMeta, EntryRef, EntrySource, Freshness, Lifecycle, StoredEntryMetadata,
    VerificationStatus,
};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{EntryId, ThreadId};
use crate::context::policy::{Actor, is_visible_to_actor};

pub(crate) struct LoadedEntryRow {
    pub entry_ref: EntryRef,
    pub author: String,
    pub source: EntrySource,
    pub kind: EntryKind,
    pub body: String,
    pub meta: StoredEntryMetadata,
    pub created_ms: i64,
    pub created_revision: i64,
    pub lifecycle: Lifecycle,
    pub stored_freshness: Freshness,
    pub verification_status: VerificationStatus,
}

pub(crate) fn load_entry_for_read(
    conn: &Connection,
    thread_id: &ThreadId,
    entry_ref: &EntryRef,
    actor: &Actor,
) -> Result<LoadedEntryRow, ContextError> {
    let row = conn
        .query_row(
            "SELECT version,author,source,kind,body,metadata,created_ms,created_revision,
                    lifecycle,freshness,verification_status
             FROM entry WHERE thread_id=?1 AND id=?2",
            rusqlite::params![thread_id.as_str(), entry_ref.id.as_str()],
            |r| {
                Ok((
                    r.get::<_, i32>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, Option<String>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, String>(9)?,
                    r.get::<_, String>(10)?,
                ))
            },
        )
        .map_err(|_| ContextError::not_found("entry not found"))?;
    let lifecycle = Lifecycle::parse_str(&row.8)?;
    let (Some(body), Some(meta_json)) = (row.4, row.5) else {
        if row.0 != entry_ref.version {
            return Err(ContextError::stale_version(
                "requested version does not match",
            ));
        }
        return Err(ContextError::gone("entry has been deleted"));
    };
    let meta: StoredEntryMetadata = serde_json::from_str(&meta_json)
        .map_err(|_| ContextError::incompatible("corrupt metadata"))?;
    if !is_visible_to_actor(meta.audience_principals.as_deref(), actor) {
        return Err(ContextError::not_found("entry not found"));
    }
    if row.0 != entry_ref.version {
        return Err(ContextError::stale_version(
            "requested version does not match",
        ));
    }
    Ok(LoadedEntryRow {
        entry_ref: entry_ref.clone(),
        author: row.1,
        source: EntrySource::parse_str(&row.2)?,
        kind: EntryKind::parse_str(&row.3)?,
        body,
        meta,
        created_ms: row.6,
        created_revision: row.7,
        lifecycle,
        stored_freshness: Freshness::parse_str(&row.9)?,
        verification_status: VerificationStatus::parse_str(&row.10)?,
    })
}

pub(crate) fn load_visible_links(
    conn: &Connection,
    thread_id: &ThreadId,
    child_id: &EntryId,
    relation: &str,
    actor: &Actor,
) -> Result<Vec<EntryRef>, ContextError> {
    let mut stmt = conn
        .prepare(
            "SELECT e.id, e.version, e.metadata FROM link l
             JOIN entry e ON e.thread_id=l.thread_id AND e.id=l.parent
             WHERE l.thread_id=?1 AND l.child=?2 AND l.relation=?3
             ORDER BY e.created_revision ASC, e.id ASC",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map(
            rusqlite::params![thread_id.as_str(), child_id.as_str(), relation],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i32>(1)?,
                    r.get::<_, Option<String>>(2)?,
                ))
            },
        )
        .map_err(map_sqlite_error)?;
    let mut out = Vec::new();
    for item in rows {
        let (id, ver, meta_raw) = item.map_err(map_sqlite_error)?;
        let visible = match meta_raw {
            None => false,
            Some(json) => {
                let m: StoredEntryMetadata = serde_json::from_str(&json)
                    .map_err(|_| ContextError::incompatible("corrupt parent metadata"))?;
                is_visible_to_actor(m.audience_principals.as_deref(), actor)
            }
        };
        if visible {
            out.push(EntryRef {
                id: EntryId::parse(id)?,
                version: ver,
            });
        }
    }
    Ok(out)
}

pub(crate) fn build_entry_meta(
    row: &LoadedEntryRow,
    freshness: Freshness,
    can_read_meta: bool,
    parent_refs: Vec<EntryRef>,
    supersedes: Option<EntryRef>,
) -> EntryMeta {
    let fallback_title = format!("{} · {}", row.kind.as_str(), row.author);
    EntryMeta {
        entry_ref: row.entry_ref.clone(),
        kind: row.kind,
        title: if can_read_meta {
            row.meta.title.clone().or(Some(fallback_title))
        } else {
            None
        },
        summary: if can_read_meta {
            row.meta.summary.clone()
        } else {
            None
        },
        tags: if can_read_meta && !row.meta.tags.is_empty() {
            Some(row.meta.tags.clone())
        } else {
            None
        },
        task_id: if can_read_meta {
            row.meta.task_id.clone()
        } else {
            None
        },
        author: row.author.clone(),
        provider: row.meta.provider.clone(),
        source: row.source,
        created_revision: row.created_revision,
        created_ms: row.created_ms,
        estimated_tokens: Some(row.meta.estimated_tokens),
        parent_refs: if can_read_meta && !parent_refs.is_empty() {
            Some(parent_refs)
        } else {
            None
        },
        supersedes: if can_read_meta { supersedes } else { None },
        related_files: if can_read_meta && !row.meta.related_files.is_empty() {
            Some(row.meta.related_files.clone())
        } else {
            None
        },
        verification_status: row.verification_status,
        freshness,
    }
}
