use std::path::Path;

use rusqlite::TransactionBehavior;

use crate::context::entry::{
    EntryKind, EntrySource, Freshness, StoredEntryMetadata, VerificationStatus,
};
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{ThreadId, generate_opaque_id};
use crate::context::policy::Actor;
use crate::context::registry::{ensure_private_dir, write_private_file_atomic};
use crate::context::resolve::evaluate_entry_freshness;
use crate::context::safety::{check_no_secrets, sanitize_plain_text};
use crate::context::store::{ContextStore, read_workspace_state};

const MAX_EXPORT_ENTRIES: usize = 500;
const MAX_EXPORT_BODY_BYTES: usize = 128 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportResult {
    pub workspace_revision: i64,
    pub entry_count: usize,
    pub bytes_written: usize,
    pub is_truncated: bool,
}

struct ExportRow {
    id: String,
    version: i32,
    author: String,
    source: EntrySource,
    kind: EntryKind,
    title: Option<String>,
    body: String,
    created_revision: i64,
    freshness: Freshness,
    verification: VerificationStatus,
}

impl ContextStore {
    pub fn export_thread_markdown(
        &mut self,
        actor: &Actor,
        thread_id: &ThreadId,
        destination: &Path,
    ) -> Result<ExportResult, ContextError> {
        if !actor.is_human() {
            return Err(ContextError::denied(
                "only user actions may export markdown",
            ));
        }
        // Single DEFERRED read snapshot eliminates STALE_CURSOR and watermark skew under writes.
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Deferred)
            .map_err(map_sqlite_error)?;
        let ws = read_workspace_state(&tx)?;
        let thread_title: String = tx
            .query_row(
                "SELECT title FROM thread WHERE id=?1",
                rusqlite::params![thread_id.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| ContextError::not_found("thread not found"))?;
        let (rows, mut is_truncated) = load_export_rows(&tx, thread_id, actor)?;
        tx.commit().map_err(map_sqlite_error)?;

        let mut sections = String::new();
        for row in &rows {
            let (body_slice, body_trunc) = cap_utf8_bytes(&row.body, MAX_EXPORT_BODY_BYTES);
            if body_trunc {
                is_truncated = true;
            }
            let heading = row.title.as_deref().unwrap_or(row.kind.as_str());
            sections.push_str(&format!(
                "## {} (`{}@v{}`)\n\n",
                sanitize_plain_text(heading),
                row.id,
                row.version
            ));
            sections.push_str(&format!(
                "- Kind: `{}` | Author: `{}` | Source: `{}` | Freshness: `{}` | Verification: `{}` | Rev: `{}`\n\n",
                row.kind.as_str(),
                sanitize_plain_text(&row.author),
                row.source.as_str(),
                row.freshness.as_str(),
                row.verification.as_str(),
                row.created_revision
            ));
            let safe_body = if check_no_secrets(body_slice).is_err() {
                "[redacted: potential secret pattern detected]".to_string()
            } else {
                sanitize_plain_text(body_slice).replace("```", "``\u{200B}`")
            };
            sections.push_str("```text\n");
            sections.push_str(&safe_body);
            if !safe_body.ends_with('\n') {
                sections.push('\n');
            }
            sections.push_str("```\n\n");
        }

        let mut md = format!(
            "# Shared Context Export: {}\n\n\
             - Thread ID: `{}`\n\
             - Watermark Revision: `{}`\n\
             - Entry Count: `{}`{}\n\
             - Export Type: One-way snapshot (SQLite remains Source of Truth)\n\n",
            sanitize_plain_text(&thread_title),
            thread_id.as_str(),
            ws.current_revision,
            rows.len(),
            if is_truncated { " (truncated)" } else { "" }
        );
        md.push_str(&sections);

        if let Some(parent) = destination.parent() {
            ensure_private_dir(parent)?;
        }
        let nonce = generate_opaque_id("exp", 6)?;
        let tmp = destination.with_extension(format!("{nonce}.tmp"));
        write_private_file_atomic(&tmp, destination, md.as_bytes())?;
        Ok(ExportResult {
            workspace_revision: ws.current_revision,
            entry_count: rows.len(),
            bytes_written: md.len(),
            is_truncated,
        })
    }
}

fn load_export_rows(
    tx: &rusqlite::Transaction<'_>,
    thread_id: &ThreadId,
    actor: &Actor,
) -> Result<(Vec<ExportRow>, bool), ContextError> {
    let limit_plus_one = i64::try_from(MAX_EXPORT_ENTRIES + 1).unwrap_or(501);
    let mut stmt = tx
        .prepare(
            "SELECT id,version,author,source,kind,body,metadata,created_revision,
                    freshness,verification_status
             FROM entry
             WHERE thread_id=?1 AND lifecycle='effective'
             ORDER BY created_revision DESC, id ASC
             LIMIT ?2",
        )
        .map_err(map_sqlite_error)?;
    let iter = stmt
        .query_map(rusqlite::params![thread_id.as_str(), limit_plus_one], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i32>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, String>(6)?,
                r.get::<_, i64>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, String>(9)?,
            ))
        })
        .map_err(map_sqlite_error)?;
    let mut rows = Vec::new();
    let mut is_truncated = false;
    for item in iter {
        let (id, version, author, src, kind_s, body, meta_s, created_revision, fresh_s, ver_s) =
            item.map_err(map_sqlite_error)?;
        if rows.len() >= MAX_EXPORT_ENTRIES {
            is_truncated = true;
            break;
        }
        let kind = EntryKind::parse_str(&kind_s)?;
        let meta: StoredEntryMetadata = serde_json::from_str(&meta_s)
            .map_err(|_| ContextError::incompatible("corrupt metadata"))?;
        let freshness = evaluate_entry_freshness(
            tx,
            thread_id.as_str(),
            &id,
            kind,
            Freshness::parse_str(&fresh_s)?,
            actor,
        )?;
        rows.push(ExportRow {
            id,
            version,
            author,
            source: EntrySource::parse_str(&src)?,
            kind,
            title: meta.title,
            body,
            created_revision,
            freshness,
            verification: VerificationStatus::parse_str(&ver_s)?,
        });
    }
    Ok((rows, is_truncated))
}

fn cap_utf8_bytes(s: &str, max_bytes: usize) -> (&str, bool) {
    if s.len() <= max_bytes {
        return (s, false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (&s[..end], true)
}
