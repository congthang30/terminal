use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, Row, params};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{ContextSessionId, WorkspaceId};
use crate::context::session_catalog::{
    ContextSessionLifecycle, ContextSessionRecord, WorkspaceSessionCatalog,
};

pub const MAX_SESSION_NAME_LEN: usize = 80;

const SELECT_SESSION_COLS: &str = "
    session_id, name, db_path, is_legacy_default,
    created_at_ms, last_active_at_ms, left_active_at_ms,
    is_selected, is_pinned, lifecycle, last_error
";

impl WorkspaceSessionCatalog {
    pub fn list_sessions(&self) -> Result<Vec<ContextSessionRecord>, ContextError> {
        let sql = format!(
            "SELECT {SELECT_SESSION_COLS} FROM context_session
             ORDER BY is_selected DESC, last_active_at_ms DESC, session_id ASC"
        );
        let mut stmt = self.conn.prepare(&sql).map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map([], |row| row_to_session_record(row, &self.workspace_id))
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(map_sqlite_error)?);
        }
        Ok(out)
    }

    pub fn get_session(
        &self,
        session_id: &ContextSessionId,
    ) -> Result<ContextSessionRecord, ContextError> {
        let sql =
            format!("SELECT {SELECT_SESSION_COLS} FROM context_session WHERE session_id = ?1");
        self.conn
            .query_row(&sql, params![session_id.as_str()], |row| {
                row_to_session_record(row, &self.workspace_id)
            })
            .optional()
            .map_err(map_sqlite_error)?
            .ok_or_else(|| ContextError::not_found("context session not found"))
    }

    pub fn get_selected_session(&self) -> Result<ContextSessionRecord, ContextError> {
        let sql = format!(
            "SELECT {SELECT_SESSION_COLS} FROM context_session
             WHERE is_selected = 1 AND lifecycle = 'active'
             LIMIT 1"
        );
        self.conn
            .query_row(&sql, [], |row| {
                row_to_session_record(row, &self.workspace_id)
            })
            .optional()
            .map_err(map_sqlite_error)?
            .ok_or_else(|| ContextError::not_found("no active selected context session"))
    }

    pub fn find_session_by_db_path(
        &self,
        db_path: &Path,
    ) -> Result<Option<ContextSessionRecord>, ContextError> {
        let target = normalize_path_for_compare(db_path);
        let sessions = self.list_sessions()?;
        Ok(sessions
            .into_iter()
            .find(|s| normalize_path_for_compare(&s.db_path) == target))
    }

    pub fn create_session(
        &mut self,
        raw_name: &str,
        now_ms: i64,
    ) -> Result<ContextSessionRecord, ContextError> {
        self.require_writable()?;
        let name = validate_session_name(raw_name)?;
        let session_id = ContextSessionId::generate()?;
        let db_path = self.session_db_path(&session_id);
        self.conn
            .execute(
                "INSERT INTO context_session(
                    session_id, name, db_path, is_legacy_default,
                    created_at_ms, last_active_at_ms, left_active_at_ms,
                    is_selected, is_pinned, lifecycle, last_error
                 ) VALUES (?1, ?2, ?3, 0, ?4, ?4, NULL, 0, 0, 'active', NULL)",
                params![
                    session_id.as_str(),
                    name,
                    db_path.to_string_lossy().as_ref(),
                    now_ms,
                ],
            )
            .map_err(map_sqlite_error)?;
        self.get_session(&session_id)
    }

    pub fn select_session(
        &mut self,
        session_id: &ContextSessionId,
        now_ms: i64,
    ) -> Result<ContextSessionRecord, ContextError> {
        self.require_writable()?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let target_lifecycle: Option<String> = tx
            .query_row(
                "SELECT lifecycle FROM context_session WHERE session_id = ?1",
                params![session_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        match target_lifecycle.as_deref() {
            Some("active") => {}
            Some(_) => {
                return Err(ContextError::denied(
                    "cannot select a session that is deleting or failed deletion",
                ));
            }
            None => return Err(ContextError::not_found("context session not found")),
        }
        // Record the first time the user leaves an upgraded legacy Default session so its 72h grace starts.
        tx.execute(
            "UPDATE context_session
             SET left_active_at_ms = ?1
             WHERE is_selected = 1
               AND is_legacy_default = 1
               AND left_active_at_ms IS NULL
               AND session_id != ?2",
            params![now_ms, session_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.execute("UPDATE context_session SET is_selected = 0", [])
            .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE context_session
             SET is_selected = 1, last_active_at_ms = MAX(last_active_at_ms, ?1)
             WHERE session_id = ?2",
            params![now_ms, session_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.commit().map_err(map_sqlite_error)?;
        self.get_session(session_id)
    }

    pub fn rename_session(
        &mut self,
        session_id: &ContextSessionId,
        raw_name: &str,
    ) -> Result<ContextSessionRecord, ContextError> {
        self.require_writable()?;
        let name = validate_session_name(raw_name)?;
        let updated = self
            .conn
            .execute(
                "UPDATE context_session SET name = ?1
                 WHERE session_id = ?2 AND lifecycle = 'active'",
                params![name, session_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        if updated == 0 {
            return Err(ContextError::not_found("active context session not found"));
        }
        self.get_session(session_id)
    }

    pub fn set_session_pinned(
        &mut self,
        session_id: &ContextSessionId,
        is_pinned: bool,
    ) -> Result<ContextSessionRecord, ContextError> {
        self.require_writable()?;
        let updated = self
            .conn
            .execute(
                "UPDATE context_session SET is_pinned = ?1
                 WHERE session_id = ?2 AND lifecycle = 'active'",
                params![i32::from(is_pinned), session_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        if updated == 0 {
            return Err(ContextError::not_found("active context session not found"));
        }
        self.get_session(session_id)
    }

    pub fn touch_session_activity(
        &mut self,
        session_id: &ContextSessionId,
        now_ms: i64,
    ) -> Result<(), ContextError> {
        if self.is_read_only {
            return Ok(());
        }
        self.conn
            .execute(
                "UPDATE context_session
                 SET last_active_at_ms = MAX(last_active_at_ms, ?1)
                 WHERE session_id = ?2 AND lifecycle = 'active'",
                params![now_ms, session_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    pub(crate) fn require_writable(&self) -> Result<(), ContextError> {
        if self.is_read_only {
            return Err(ContextError::denied("session catalog is read-only"));
        }
        Ok(())
    }
}

pub fn storage_bytes_for_session(record: &ContextSessionRecord) -> u64 {
    let base = &record.db_path;
    let raw = base.to_string_lossy();
    let paths = [
        base.clone(),
        PathBuf::from(format!("{raw}-wal")),
        PathBuf::from(format!("{raw}-shm")),
        PathBuf::from(format!("{raw}-journal")),
    ];
    paths
        .iter()
        .filter_map(|p| fs::metadata(p).ok().map(|m| m.len()))
        .sum()
}

pub(crate) fn row_to_session_record(
    row: &Row<'_>,
    workspace_id: &WorkspaceId,
) -> rusqlite::Result<ContextSessionRecord> {
    let sid_raw: String = row.get(0)?;
    let lifecycle_raw: String = row.get(9)?;
    let session_id = ContextSessionId::parse(sid_raw).map_err(|err| to_sql_err(0, err.message))?;
    let lifecycle = ContextSessionLifecycle::parse_str(&lifecycle_raw)
        .map_err(|err| to_sql_err(9, err.message))?;
    let db_raw: String = row.get(2)?;
    Ok(ContextSessionRecord {
        session_id,
        workspace_id: workspace_id.clone(),
        name: row.get(1)?,
        db_path: PathBuf::from(db_raw),
        is_legacy_default: row.get::<_, i32>(3)? != 0,
        created_at_ms: row.get(4)?,
        last_active_at_ms: row.get(5)?,
        left_active_at_ms: row.get(6)?,
        is_selected: row.get::<_, i32>(7)? != 0,
        is_pinned: row.get::<_, i32>(8)? != 0,
        lifecycle,
        last_error: row.get(10)?,
    })
}

fn to_sql_err(col: usize, message: String) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(
        col,
        rusqlite::types::Type::Text,
        Box::new(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            message,
        )),
    )
}

fn validate_session_name(raw: &str) -> Result<String, ContextError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_SESSION_NAME_LEN {
        return Err(ContextError::invalid("session name length out of range"));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(ContextError::invalid("session name contains control chars"));
    }
    Ok(trimmed.to_string())
}

fn normalize_path_for_compare(path: &Path) -> String {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let raw = canonical.to_string_lossy().replace('\\', "/");
    let stripped = raw.strip_prefix("//?/").unwrap_or(&raw);
    if cfg!(windows) {
        stripped.to_ascii_lowercase()
    } else {
        stripped.to_string()
    }
}
