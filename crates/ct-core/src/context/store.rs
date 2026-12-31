use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OpenFlags, Transaction};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{MAX_SAFE_INT, StoreEpoch, WorkspaceId};
use crate::context::policy::ContextClock;
use crate::context::registry::{ensure_private_dir, set_private_file_mode};
use crate::context::schema::{migrate_schema, supports_wal_safely};

pub const SOFT_QUOTA_BYTES: u64 = 256 * 1024 * 1024;
pub const HARD_QUOTA_BYTES: u64 = 512 * 1024 * 1024;
pub const DEFAULT_BUSY_TIMEOUT_MS: i32 = 150;

#[derive(Debug, Clone)]
pub struct StoreConfig {
    pub workspace_id: WorkspaceId,
    pub allow_migrate: bool,
    pub soft_quota_bytes: u64,
    pub hard_quota_bytes: u64,
    pub clock: ContextClock,
}

impl StoreConfig {
    pub fn for_app(workspace_id: WorkspaceId) -> Self {
        Self {
            workspace_id,
            allow_migrate: true,
            soft_quota_bytes: SOFT_QUOTA_BYTES,
            hard_quota_bytes: HARD_QUOTA_BYTES,
            clock: ContextClock::System,
        }
    }

    pub fn for_adapter(workspace_id: WorkspaceId) -> Self {
        Self {
            workspace_id,
            allow_migrate: false,
            soft_quota_bytes: SOFT_QUOTA_BYTES,
            hard_quota_bytes: HARD_QUOTA_BYTES,
            clock: ContextClock::System,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceState {
    pub id: WorkspaceId,
    pub store_epoch: StoreEpoch,
    pub policy_epoch: i64,
    pub enabled: bool,
    pub current_revision: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StorageUsage {
    pub total_bytes: u64,
    pub is_soft_exceeded: bool,
    pub is_hard_exceeded: bool,
}

pub struct ContextStore {
    pub(crate) conn: Connection,
    pub(crate) db_path: Option<PathBuf>,
    pub(crate) config: StoreConfig,
}

impl ContextStore {
    pub fn open(db_path: &Path, config: StoreConfig) -> Result<Self, ContextError> {
        if let Some(parent) = db_path.parent() {
            ensure_private_dir(parent)?;
        }
        let flags = if config.allow_migrate {
            OpenFlags::SQLITE_OPEN_READ_WRITE
                | OpenFlags::SQLITE_OPEN_CREATE
                | OpenFlags::SQLITE_OPEN_NO_MUTEX
        } else {
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX
        };
        let mut conn = Connection::open_with_flags(db_path, flags).map_err(map_sqlite_error)?;
        set_private_file_mode(db_path)?;
        configure_connection(&conn, true)?;
        let initial_epoch = StoreEpoch::generate()?;
        migrate_schema(
            &mut conn,
            config.allow_migrate,
            config.workspace_id.as_str(),
            initial_epoch.as_str(),
        )?;
        verify_workspace_row(&conn, &config.workspace_id)?;
        Ok(Self {
            conn,
            db_path: Some(db_path.to_path_buf()),
            config,
        })
    }

    pub fn open_in_memory(config: StoreConfig) -> Result<Self, ContextError> {
        let mut conn = Connection::open_in_memory().map_err(map_sqlite_error)?;
        configure_connection(&conn, false)?;
        let initial_epoch = StoreEpoch::generate()?;
        migrate_schema(
            &mut conn,
            true,
            config.workspace_id.as_str(),
            initial_epoch.as_str(),
        )?;
        verify_workspace_row(&conn, &config.workspace_id)?;
        Ok(Self {
            conn,
            db_path: None,
            config,
        })
    }

    pub fn db_path(&self) -> Option<&Path> {
        self.db_path.as_deref()
    }

    pub fn clock(&self) -> &ContextClock {
        &self.config.clock
    }

    pub fn now_ms(&self) -> i64 {
        self.config.clock.now_ms()
    }

    pub fn workspace_id(&self) -> &WorkspaceId {
        &self.config.workspace_id
    }

    pub fn workspace_state(&self) -> Result<WorkspaceState, ContextError> {
        read_workspace_state(&self.conn)
    }

    pub fn storage_usage(&self) -> StorageUsage {
        let total_bytes = self.db_path.as_deref().map_or(0, measure_db_files_bytes);
        StorageUsage {
            total_bytes,
            is_soft_exceeded: total_bytes >= self.config.soft_quota_bytes,
            is_hard_exceeded: total_bytes >= self.config.hard_quota_bytes,
        }
    }

    pub(crate) fn check_quota_for_write(&self, extra_bytes: u64) -> Result<(), ContextError> {
        let used = self.storage_usage().total_bytes;
        if used.saturating_add(extra_bytes) > self.config.hard_quota_bytes {
            return Err(ContextError::quota(
                "workspace context storage quota exceeded",
            ));
        }
        Ok(())
    }

    pub fn set_workspace_enabled(&mut self, enabled: bool) -> Result<WorkspaceState, ContextError> {
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let rev = allocate_revision_tx(&tx)?;
        let flag = i32::from(enabled);
        tx.execute(
            "UPDATE workspace SET enabled=?1, policy_epoch=policy_epoch+1 WHERE singleton=1",
            rusqlite::params![flag],
        )
        .map_err(map_sqlite_error)?;
        if !enabled {
            tx.execute(
                "UPDATE grant_binding SET revoked_ms=?1 WHERE revoked_ms IS NULL",
                rusqlite::params![now_ms],
            )
            .map_err(map_sqlite_error)?;
        }
        emit_notice_tx(
            &tx,
            rev,
            0,
            None,
            self.config.workspace_id.as_str(),
            "workspace_policy",
        )?;
        let state = read_workspace_state(&tx)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(state)
    }

    pub fn checkpoint_wal(&self) -> Result<(), ContextError> {
        if self.db_path.is_none() {
            return Ok(());
        }
        self.conn
            .execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(map_sqlite_error)
    }
}

pub(crate) fn configure_connection(conn: &Connection, is_file: bool) -> Result<(), ContextError> {
    let pragmas = if is_file {
        let j = if supports_wal_safely() {
            "WAL"
        } else {
            "DELETE"
        };
        format!(
            "PRAGMA foreign_keys=ON; PRAGMA busy_timeout={DEFAULT_BUSY_TIMEOUT_MS}; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-16000; PRAGMA journal_mode={j}; PRAGMA synchronous=FULL; PRAGMA wal_autocheckpoint=1000;"
        )
    } else {
        format!(
            "PRAGMA foreign_keys=ON; PRAGMA busy_timeout={DEFAULT_BUSY_TIMEOUT_MS}; PRAGMA temp_store=MEMORY; PRAGMA cache_size=-16000;"
        )
    };
    conn.execute_batch(&pragmas).map_err(map_sqlite_error)
}

fn verify_workspace_row(conn: &Connection, expected: &WorkspaceId) -> Result<(), ContextError> {
    let state = read_workspace_state(conn)?;
    if &state.id != expected {
        return Err(ContextError::incompatible(
            "workspace id mismatch in database",
        ));
    }
    Ok(())
}

pub(crate) fn read_workspace_state(conn: &Connection) -> Result<WorkspaceState, ContextError> {
    let row = conn
        .query_row(
            "SELECT id,store_epoch,policy_epoch,enabled,current_revision FROM workspace WHERE singleton=1",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, i32>(3)?,
                    r.get::<_, i64>(4)?,
                ))
            },
        )
        .map_err(map_sqlite_error)?;
    Ok(WorkspaceState {
        id: WorkspaceId::parse(row.0)?,
        store_epoch: StoreEpoch::parse(row.1)?,
        policy_epoch: row.2,
        enabled: row.3 != 0,
        current_revision: row.4,
    })
}

pub(crate) fn allocate_revision_tx(tx: &Transaction<'_>) -> Result<i64, ContextError> {
    let cur: i64 = tx
        .query_row(
            "SELECT current_revision FROM workspace WHERE singleton=1",
            [],
            |r| r.get(0),
        )
        .map_err(map_sqlite_error)?;
    if cur >= MAX_SAFE_INT {
        return Err(ContextError::incompatible("workspace revision overflow"));
    }
    tx.query_row(
        "UPDATE workspace SET current_revision=current_revision+1 WHERE singleton=1 RETURNING current_revision",
        [],
        |r| r.get(0),
    )
    .map_err(map_sqlite_error)
}

pub(crate) fn emit_notice_tx(
    tx: &Transaction<'_>,
    workspace_revision: i64,
    ordinal: i64,
    thread_id: Option<&str>,
    entity_id: &str,
    kind: &str,
) -> Result<(), ContextError> {
    tx.execute(
        "INSERT INTO change_notice(workspace_revision,ordinal,thread_id,entity_id,kind)
         VALUES(?1,?2,?3,?4,?5)",
        rusqlite::params![workspace_revision, ordinal, thread_id, entity_id, kind],
    )
    .map_err(map_sqlite_error)?;
    Ok(())
}

pub(crate) fn measure_db_files_bytes(db_path: &Path) -> u64 {
    let base = db_path.as_os_str().to_string_lossy();
    let wal = PathBuf::from(format!("{base}-wal"));
    let shm = PathBuf::from(format!("{base}-shm"));
    let main_len = fs::metadata(db_path).map_or(0, |m| m.len());
    let wal_len = fs::metadata(wal).map_or(0, |m| m.len());
    let shm_len = fs::metadata(shm).map_or(0, |m| m.len());
    main_len.saturating_add(wal_len).saturating_add(shm_len)
}
