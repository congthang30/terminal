use std::path::Path;

use rusqlite::{Connection, OpenFlags};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{StoreEpoch, WorkspaceId};
use crate::context::schema::{migrate_schema, supports_wal_safely};
use crate::context::store::{
    ContextStore, DEFAULT_BUSY_TIMEOUT_MS, StoreConfig, read_workspace_state,
};

impl ContextStore {
    /// Opens an existing workspace store read-write without creating a missing file.
    pub fn open_existing(db_path: &Path, config: StoreConfig) -> Result<Self, ContextError> {
        if !db_path.is_file() {
            return Err(ContextError::not_found(
                "context session database does not exist",
            ));
        }
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let mut conn = Connection::open_with_flags(db_path, flags).map_err(map_sqlite_error)?;
        let mut pragmas = format!(
            "PRAGMA busy_timeout={DEFAULT_BUSY_TIMEOUT_MS}; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;"
        );
        if supports_wal_safely() {
            pragmas.push_str(" PRAGMA journal_mode=WAL;");
        }
        conn.execute_batch(&pragmas).map_err(map_sqlite_error)?;
        let initial_epoch = StoreEpoch::generate()?;
        migrate_schema(
            &mut conn,
            false,
            config.workspace_id.as_str(),
            initial_epoch.as_str(),
        )?;
        verify_ro_workspace(&conn, &config.workspace_id)?;
        Ok(Self {
            conn,
            db_path: Some(db_path.to_path_buf()),
            config,
        })
    }

    /// Opens an existing workspace store strictly read-only, falling back to SQLite `immutable=1`
    /// URI mode when a sandboxed process (e.g., Codex `workspace-write`) cannot open `-shm` RW.
    pub fn open_read_only(db_path: &Path, workspace_id: WorkspaceId) -> Result<Self, ContextError> {
        let normal = open_ro_connection(db_path, false).and_then(|conn| {
            verify_ro_workspace(&conn, &workspace_id)?;
            Ok(conn)
        });
        let conn = match normal {
            Ok(c) => c,
            Err(_) => {
                let c = open_ro_connection(db_path, true)?;
                verify_ro_workspace(&c, &workspace_id)?;
                c
            }
        };
        Ok(Self {
            conn,
            db_path: Some(db_path.to_path_buf()),
            config: StoreConfig::for_adapter(workspace_id),
        })
    }
}

fn open_ro_connection(db_path: &Path, immutable: bool) -> Result<Connection, ContextError> {
    let conn = if immutable {
        let uri = format!("file:{}?immutable=1", encode_sqlite_uri_path(db_path));
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        Connection::open_with_flags(uri, flags).map_err(map_sqlite_error)?
    } else {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        Connection::open_with_flags(db_path, flags).map_err(map_sqlite_error)?
    };
    conn.execute_batch(&format!(
        "PRAGMA busy_timeout={DEFAULT_BUSY_TIMEOUT_MS}; PRAGMA query_only=ON;"
    ))
    .map_err(map_sqlite_error)?;
    Ok(conn)
}

fn verify_ro_workspace(conn: &Connection, expected: &WorkspaceId) -> Result<(), ContextError> {
    let state = read_workspace_state(conn)?;
    if &state.id != expected {
        return Err(ContextError::incompatible(
            "workspace id mismatch in database",
        ));
    }
    Ok(())
}

fn encode_sqlite_uri_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '?' => out.push_str("%3F"),
            '#' => out.push_str("%23"),
            '%' => out.push_str("%25"),
            _ => out.push(ch),
        }
    }
    out
}
