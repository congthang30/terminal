use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, params};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{ContextSessionId, WorkspaceId};
use crate::context::policy::ContextClock;
use crate::context::registry::{ensure_private_dir, set_private_file_mode};
use crate::context::schema::supports_wal_safely;

pub const CATALOG_DB_FILENAME: &str = "session_catalog.sqlite";
pub const CATALOG_BUSY_TIMEOUT_MS: i32 = 500;
pub const DEFAULT_CONTEXT_SESSION_NAME: &str = "Default";

const CATALOG_DDL: &str = "
CREATE TABLE IF NOT EXISTS context_session (
    session_id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    db_path TEXT NOT NULL,
    is_legacy_default INTEGER NOT NULL DEFAULT 0 CHECK(is_legacy_default IN (0, 1)),
    created_at_ms INTEGER NOT NULL,
    last_active_at_ms INTEGER NOT NULL,
    left_active_at_ms INTEGER,
    is_selected INTEGER NOT NULL DEFAULT 0 CHECK(is_selected IN (0, 1)),
    is_pinned INTEGER NOT NULL DEFAULT 0 CHECK(is_pinned IN (0, 1)),
    lifecycle TEXT NOT NULL DEFAULT 'active' CHECK(lifecycle IN ('active', 'deleting', 'delete_failed')),
    last_error TEXT
);

CREATE TABLE IF NOT EXISTS session_lease (
    lease_id TEXT PRIMARY KEY,
    session_id TEXT NOT NULL,
    holder_kind TEXT NOT NULL,
    holder_pid INTEGER NOT NULL,
    holder_key TEXT NOT NULL,
    acquired_at_ms INTEGER NOT NULL,
    heartbeat_ms INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_session_lease_sid ON session_lease(session_id);
CREATE INDEX IF NOT EXISTS idx_session_lease_holder ON session_lease(holder_kind, holder_key);

CREATE TABLE IF NOT EXISTS native_conversation_link (
    provider TEXT NOT NULL,
    native_conv_id TEXT NOT NULL,
    session_id TEXT NOT NULL,
    is_deleted INTEGER NOT NULL DEFAULT 0 CHECK(is_deleted IN (0, 1)),
    linked_at_ms INTEGER NOT NULL,
    PRIMARY KEY (provider, native_conv_id)
);

CREATE INDEX IF NOT EXISTS idx_native_link_sid ON native_conversation_link(session_id);
";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContextSessionLifecycle {
    Active,
    Deleting,
    DeleteFailed,
}

impl ContextSessionLifecycle {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Deleting => "deleting",
            Self::DeleteFailed => "delete_failed",
        }
    }

    pub fn parse_str(raw: &str) -> Result<Self, ContextError> {
        match raw {
            "active" => Ok(Self::Active),
            "deleting" => Ok(Self::Deleting),
            "delete_failed" => Ok(Self::DeleteFailed),
            other => Err(ContextError::incompatible(format!(
                "unknown context session lifecycle: {other}"
            ))),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextSessionRecord {
    pub session_id: ContextSessionId,
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub db_path: PathBuf,
    pub is_legacy_default: bool,
    pub created_at_ms: i64,
    pub last_active_at_ms: i64,
    pub left_active_at_ms: Option<i64>,
    pub is_selected: bool,
    pub is_pinned: bool,
    pub lifecycle: ContextSessionLifecycle,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NativeConversationLink {
    pub provider: String,
    pub native_conv_id: String,
    pub session_id: ContextSessionId,
    pub is_deleted: bool,
    pub linked_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SessionCleanupReport {
    pub deleted_sessions: Vec<ContextSessionId>,
    pub failed_sessions: Vec<(ContextSessionId, String)>,
    pub skipped_protected: usize,
}

pub struct WorkspaceSessionCatalog {
    pub(crate) conn: Connection,
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) workspace_dir: PathBuf,
    pub(crate) clock: ContextClock,
    pub(crate) is_read_only: bool,
}

impl WorkspaceSessionCatalog {
    pub fn open(
        workspace_dir: &Path,
        workspace_id: WorkspaceId,
        clock: ContextClock,
    ) -> Result<Self, ContextError> {
        ensure_private_dir(workspace_dir)?;
        let catalog_path = workspace_dir.join(CATALOG_DB_FILENAME);
        let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(&catalog_path, flags).map_err(map_sqlite_error)?;
        set_private_file_mode(&catalog_path)?;
        configure_catalog_connection(&conn, true)?;
        conn.execute_batch(CATALOG_DDL).map_err(map_sqlite_error)?;
        let mut catalog = Self {
            conn,
            workspace_id,
            workspace_dir: workspace_dir.to_path_buf(),
            clock,
            is_read_only: false,
        };
        catalog.ensure_default_session_registered()?;
        Ok(catalog)
    }

    pub fn open_read_only(
        workspace_dir: &Path,
        workspace_id: WorkspaceId,
        clock: ContextClock,
    ) -> Result<Self, ContextError> {
        let catalog_path = workspace_dir.join(CATALOG_DB_FILENAME);
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let conn = Connection::open_with_flags(&catalog_path, flags).map_err(map_sqlite_error)?;
        configure_catalog_connection(&conn, false)?;
        Ok(Self {
            conn,
            workspace_id,
            workspace_dir: workspace_dir.to_path_buf(),
            clock,
            is_read_only: true,
        })
    }

    pub fn now_ms(&self) -> i64 {
        self.clock.now_ms()
    }

    pub fn workspace_id(&self) -> &WorkspaceId {
        &self.workspace_id
    }

    pub fn workspace_dir(&self) -> &Path {
        &self.workspace_dir
    }

    pub fn legacy_db_path(&self) -> PathBuf {
        self.workspace_dir.join("context.sqlite")
    }

    pub fn session_db_path(&self, session_id: &ContextSessionId) -> PathBuf {
        if session_id.is_default_session() {
            self.legacy_db_path()
        } else {
            self.workspace_dir
                .join("sessions")
                .join(session_id.as_str())
                .join("context.sqlite")
        }
    }

    pub fn ensure_default_session_registered(&mut self) -> Result<(), ContextError> {
        if self.is_read_only {
            return Ok(());
        }
        let now_ms = self.now_ms();
        let default_id = ContextSessionId::default_session();
        let legacy_path = self.legacy_db_path();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let total: i64 = tx
            .query_row("SELECT COUNT(*) FROM context_session", [], |r| r.get(0))
            .map_err(map_sqlite_error)?;
        if total == 0 {
            tx.execute(
                "INSERT INTO context_session(
                    session_id, name, db_path, is_legacy_default,
                    created_at_ms, last_active_at_ms, left_active_at_ms,
                    is_selected, is_pinned, lifecycle, last_error
                 ) VALUES (?1, ?2, ?3, 1, 0, ?4, NULL, 1, 0, 'active', NULL)",
                params![
                    default_id.as_str(),
                    DEFAULT_CONTEXT_SESSION_NAME,
                    legacy_path.to_string_lossy().as_ref(),
                    now_ms,
                ],
            )
            .map_err(map_sqlite_error)?;
        } else {
            let selected_count: i64 = tx
                .query_row(
                    "SELECT COUNT(*) FROM context_session WHERE is_selected = 1 AND lifecycle = 'active'",
                    [],
                    |r| r.get(0),
                )
                .map_err(map_sqlite_error)?;
            if selected_count == 0 {
                tx.execute(
                    "UPDATE context_session SET is_selected = 1
                     WHERE session_id = (
                         SELECT session_id FROM context_session
                         WHERE lifecycle = 'active'
                         ORDER BY last_active_at_ms DESC, session_id ASC
                         LIMIT 1
                     )",
                    [],
                )
                .map_err(map_sqlite_error)?;
            }
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(())
    }
}

pub fn workspace_dir_from_db_path(db_path: &Path) -> Option<PathBuf> {
    let parent = db_path.parent()?;
    let grand = parent.parent();
    if grand.and_then(|p| p.file_name()).and_then(|n| n.to_str()) == Some("sessions") {
        grand.and_then(|p| p.parent()).map(Path::to_path_buf)
    } else {
        Some(parent.to_path_buf())
    }
}

pub fn session_id_from_db_path(db_path: &Path) -> ContextSessionId {
    if let Some(parent) = db_path.parent()
        && let Some(grand) = parent.parent()
        && grand.file_name().and_then(|n| n.to_str()) == Some("sessions")
        && let Some(name) = parent.file_name().and_then(|n| n.to_str())
        && let Ok(id) = ContextSessionId::parse(name)
    {
        return id;
    }
    ContextSessionId::default_session()
}

fn configure_catalog_connection(conn: &Connection, writable: bool) -> Result<(), ContextError> {
    let mut pragmas = format!("PRAGMA busy_timeout={CATALOG_BUSY_TIMEOUT_MS};");
    if writable {
        if supports_wal_safely() {
            pragmas.push_str(" PRAGMA journal_mode=WAL;");
        }
        pragmas.push_str(" PRAGMA synchronous=NORMAL;");
    } else {
        pragmas.push_str(" PRAGMA query_only=ON;");
    }
    conn.execute_batch(&pragmas).map_err(map_sqlite_error)?;
    Ok(())
}
