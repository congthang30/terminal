use rusqlite::{Connection, Transaction, TransactionBehavior};

use crate::context::entry::StoredEntryMetadata;
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::ThreadId;
use crate::context::search_norm::{build_fts5_query, fold_vietnamese_search};
use crate::context::store::ContextStore;

pub const MAX_FTS_CANDIDATES: i64 = 250;

pub(crate) fn upsert_entry_fts_tx(
    tx: &Transaction<'_>,
    thread_id: &str,
    entry_id: &str,
    meta: &StoredEntryMetadata,
    body: &str,
) -> Result<(), ContextError> {
    delete_entry_fts_tx(tx, entry_id)?;
    let title_f = fold_vietnamese_search(meta.title.as_deref().unwrap_or(""));
    let summary_f = fold_vietnamese_search(meta.summary.as_deref().unwrap_or(""));
    let tags_f = fold_vietnamese_search(&meta.tags.join(" "));
    let files_f = fold_vietnamese_search(&meta.related_files.join(" "));
    let body_f = fold_vietnamese_search(body);
    tx.execute(
        "INSERT INTO entry_fts(
           entry_id, thread_id, title_folded, summary_folded, tags_folded, files_folded, body_folded
         ) VALUES(?1,?2,?3,?4,?5,?6,?7)",
        rusqlite::params![
            entry_id, thread_id, title_f, summary_f, tags_f, files_f, body_f
        ],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

pub(crate) fn delete_entry_fts_tx(
    tx: &Transaction<'_>,
    entry_id: &str,
) -> Result<(), ContextError> {
    tx.execute(
        "DELETE FROM entry_fts WHERE entry_id=?1",
        rusqlite::params![entry_id],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

pub(crate) fn invalidate_summary_cache_tx(
    tx: &Transaction<'_>,
    thread_id: &str,
) -> Result<(), ContextError> {
    tx.execute(
        "DELETE FROM thread_summary_cache WHERE thread_id=?1",
        rusqlite::params![thread_id],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

pub(crate) fn backfill_fts_tx(tx: &Transaction<'_>) -> Result<usize, ContextError> {
    tx.execute("DELETE FROM entry_fts", [])
        .map_err(map_sqlite_error)?;
    let rows: Vec<(String, String, String, String)> = {
        let mut stmt = tx
            .prepare(
                "SELECT id, thread_id, metadata, body
                 FROM entry
                 WHERE lifecycle='effective' AND body IS NOT NULL AND metadata IS NOT NULL",
            )
            .map_err(map_sqlite_error)?;
        let mapped = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut acc = Vec::new();
        for item in mapped {
            acc.push(item.map_err(map_sqlite_error)?);
        }
        acc
    };
    for (eid, tid, meta_json, body) in &rows {
        let meta: StoredEntryMetadata = serde_json::from_str(meta_json)
            .map_err(|_| ContextError::incompatible("corrupt metadata during fts rebuild"))?;
        upsert_entry_fts_tx(tx, tid, eid, &meta, body)?;
    }
    Ok(rows.len())
}

pub(crate) fn query_fts_candidates(
    conn: &Connection,
    thread_id: &ThreadId,
    raw_query: &str,
) -> Result<Option<Vec<(String, f64)>>, ContextError> {
    let Some(match_expr) = build_fts5_query(raw_query) else {
        return Ok(None);
    };
    let mut stmt = conn
        .prepare(
            "SELECT entry_id, bm25(entry_fts, 0.0, 0.0, 4.0, 2.5, 2.0, 2.0, 1.0) AS rank
             FROM entry_fts
             WHERE entry_fts MATCH ?1 AND thread_id=?2
             ORDER BY rank ASC
             LIMIT ?3",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map(
            rusqlite::params![match_expr, thread_id.as_str(), MAX_FTS_CANDIDATES],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)),
        )
        .map_err(map_sqlite_error)?;
    let mut out = Vec::new();
    for item in rows {
        out.push(item.map_err(map_sqlite_error)?);
    }
    Ok(Some(out))
}

impl ContextStore {
    pub fn rebuild_search_index(&mut self) -> Result<usize, ContextError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let count = backfill_fts_tx(&tx)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(count)
    }

    pub fn fts_row_count(&self, entry_id: &str) -> Result<i64, ContextError> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM entry_fts WHERE entry_id=?1",
                rusqlite::params![entry_id],
                |r| r.get(0),
            )
            .map_err(map_sqlite_error)
    }
}
