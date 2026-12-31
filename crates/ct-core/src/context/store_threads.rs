use rusqlite::TransactionBehavior;

use crate::context::entry::ThreadRecord;
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::ThreadId;
use crate::context::safety::{MAX_TITLE_CHARS, validate_optional_text};
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};

impl ContextStore {
    pub fn create_thread(&mut self, title: &str) -> Result<ThreadRecord, ContextError> {
        let Some(clean_title) =
            validate_optional_text(Some(title), MAX_TITLE_CHARS, "thread title")?
        else {
            return Err(ContextError::invalid("thread title cannot be empty"));
        };
        let thread_id = ThreadId::generate()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "INSERT INTO thread(id,title,archived,last_changed_revision) VALUES(?1,?2,0,?3)",
            rusqlite::params![thread_id.as_str(), clean_title, rev],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(thread_id.as_str()),
            thread_id.as_str(),
            "thread_created",
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(ThreadRecord {
            id: thread_id,
            title: clean_title,
            archived: false,
            last_changed_revision: rev,
        })
    }

    pub fn list_threads(&self, include_archived: bool) -> Result<Vec<ThreadRecord>, ContextError> {
        let sql = if include_archived {
            "SELECT id,title,archived,last_changed_revision FROM thread ORDER BY last_changed_revision DESC, id ASC"
        } else {
            "SELECT id,title,archived,last_changed_revision FROM thread WHERE archived=0 ORDER BY last_changed_revision DESC, id ASC"
        };
        let mut stmt = self.conn.prepare(sql).map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i32>(2)?,
                    r.get::<_, i64>(3)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in rows {
            let (id, title, archived, rev) = item.map_err(map_sqlite_error)?;
            out.push(ThreadRecord {
                id: ThreadId::parse(id)?,
                title,
                archived: archived != 0,
                last_changed_revision: rev,
            });
        }
        Ok(out)
    }

    pub fn get_thread(&self, thread_id: &ThreadId) -> Result<Option<ThreadRecord>, ContextError> {
        let mut stmt = self
            .conn
            .prepare("SELECT id,title,archived,last_changed_revision FROM thread WHERE id=?1")
            .map_err(map_sqlite_error)?;
        let mut rows = stmt
            .query(rusqlite::params![thread_id.as_str()])
            .map_err(map_sqlite_error)?;
        let Some(row) = rows.next().map_err(map_sqlite_error)? else {
            return Ok(None);
        };
        Ok(Some(ThreadRecord {
            id: ThreadId::parse(row.get::<_, String>(0).map_err(map_sqlite_error)?)?,
            title: row.get::<_, String>(1).map_err(map_sqlite_error)?,
            archived: row.get::<_, i32>(2).map_err(map_sqlite_error)? != 0,
            last_changed_revision: row.get::<_, i64>(3).map_err(map_sqlite_error)?,
        }))
    }

    pub fn rename_thread(
        &mut self,
        thread_id: &ThreadId,
        new_title: &str,
    ) -> Result<ThreadRecord, ContextError> {
        let Some(clean_title) =
            validate_optional_text(Some(new_title), MAX_TITLE_CHARS, "thread title")?
        else {
            return Err(ContextError::invalid("thread title cannot be empty"));
        };
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let archived: i32 = tx
            .query_row(
                "SELECT archived FROM thread WHERE id=?1",
                rusqlite::params![thread_id.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| ContextError::not_found("thread not found"))?;
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE thread SET title=?1, last_changed_revision=?2 WHERE id=?3",
            rusqlite::params![clean_title, rev, thread_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(thread_id.as_str()),
            thread_id.as_str(),
            "thread_renamed",
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(ThreadRecord {
            id: thread_id.clone(),
            title: clean_title,
            archived: archived != 0,
            last_changed_revision: rev,
        })
    }

    pub fn archive_thread(&mut self, thread_id: &ThreadId) -> Result<ThreadRecord, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let title: String = tx
            .query_row(
                "SELECT title FROM thread WHERE id=?1",
                rusqlite::params![thread_id.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| ContextError::not_found("thread not found"))?;
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE thread SET archived=1, last_changed_revision=?1 WHERE id=?2",
            rusqlite::params![rev, thread_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE grant_binding SET revoked_ms=?1 WHERE thread_id=?2 AND revoked_ms IS NULL",
            rusqlite::params![now_ms, thread_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(thread_id.as_str()),
            thread_id.as_str(),
            "thread_archived",
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(ThreadRecord {
            id: thread_id.clone(),
            title,
            archived: true,
            last_changed_revision: rev,
        })
    }

    pub fn restore_thread(&mut self, thread_id: &ThreadId) -> Result<ThreadRecord, ContextError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let title: String = tx
            .query_row(
                "SELECT title FROM thread WHERE id=?1",
                rusqlite::params![thread_id.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| ContextError::not_found("thread not found"))?;
        let rev = allocate_revision_tx(&tx)?;
        tx.execute(
            "UPDATE thread SET archived=0, last_changed_revision=?1 WHERE id=?2",
            rusqlite::params![rev, thread_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            0,
            Some(thread_id.as_str()),
            thread_id.as_str(),
            "thread_restored",
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(ThreadRecord {
            id: thread_id.clone(),
            title,
            archived: false,
            last_changed_revision: rev,
        })
    }
}
