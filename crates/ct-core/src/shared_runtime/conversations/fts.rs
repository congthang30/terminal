use rusqlite::Transaction;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::search_norm::fold_vietnamese_search;

pub(crate) fn insert_conversation_fts_tx(
    tx: &Transaction<'_>,
    workspace_id: &str,
    conversation_id: &str,
    message_id: &str,
    role: &str,
    raw_body: &str,
) -> Result<(), ContextError> {
    let folded = fold_vietnamese_search(raw_body);
    tx.execute(
        "INSERT INTO conversation_message_fts(message_id,conversation_id,workspace_id,role,folded_body,raw_body)
         VALUES(?1,?2,?3,?4,?5,?6)",
        rusqlite::params![message_id, conversation_id, workspace_id, role, folded, raw_body],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

pub(crate) fn upsert_conversation_fts_tx(
    tx: &Transaction<'_>,
    workspace_id: &str,
    conversation_id: &str,
    message_id: &str,
    role: &str,
    raw_body: &str,
) -> Result<(), ContextError> {
    tx.execute(
        "DELETE FROM conversation_message_fts WHERE message_id=?1",
        [message_id],
    )
    .map_err(map_sqlite_error)?;
    insert_conversation_fts_tx(
        tx,
        workspace_id,
        conversation_id,
        message_id,
        role,
        raw_body,
    )
}

pub(crate) fn delete_conversation_fts_tx(
    tx: &Transaction<'_>,
    conversation_id: &str,
) -> Result<(), ContextError> {
    tx.execute(
        "DELETE FROM conversation_message_fts WHERE conversation_id=?1",
        [conversation_id],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

pub(crate) fn delete_message_fts_tx(
    tx: &Transaction<'_>,
    message_id: &str,
) -> Result<(), ContextError> {
    tx.execute(
        "DELETE FROM conversation_message_fts WHERE message_id=?1",
        [message_id],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

pub(crate) fn backfill_conversation_fts_tx(tx: &Transaction<'_>) -> Result<usize, ContextError> {
    tx.execute("DELETE FROM conversation_message_fts", [])
        .map_err(map_sqlite_error)?;
    let mut stmt = tx
        .prepare(
            "SELECT c.workspace_id,m.conversation_id,m.message_id,m.role,r.body
             FROM conversation_message m
             JOIN conversation c ON c.conversation_id=m.conversation_id
             JOIN message_revision r ON r.message_id=m.message_id AND r.revision_no=m.current_revision
             WHERE c.deleted_ms IS NULL AND m.deleted_ms IS NULL",
        )
        .map_err(map_sqlite_error)?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
            ))
        })
        .map_err(map_sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_sqlite_error)?;
    drop(stmt);
    let mut count = 0usize;
    for (workspace_id, conversation_id, message_id, role, body) in rows {
        upsert_conversation_fts_tx(
            tx,
            &workspace_id,
            &conversation_id,
            &message_id,
            &role,
            &body,
        )?;
        count += 1;
    }
    Ok(count)
}
