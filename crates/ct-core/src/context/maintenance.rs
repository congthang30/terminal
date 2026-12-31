use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags, TransactionBehavior};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{StoreEpoch, WorkspaceId, generate_opaque_id};
use crate::context::registry::{ensure_private_dir, set_private_file_mode};
use crate::context::schema::{CURRENT_SCHEMA_VERSION, read_user_version};
use crate::context::store::{ContextStore, configure_connection, read_workspace_state};

impl ContextStore {
    pub fn backup_to(&self, destination: &Path) -> Result<(), ContextError> {
        if let Some(parent) = destination.parent() {
            ensure_private_dir(parent)?;
        }
        let nonce = generate_opaque_id("bkp", 6)?;
        let tmp = destination.with_extension(format!("{nonce}.tmp"));
        let mut dst = Connection::open(&tmp).map_err(map_sqlite_error)?;
        set_private_file_mode(&tmp)?;
        let backup = Backup::new(&self.conn, &mut dst).map_err(map_sqlite_error)?;
        backup
            .run_to_completion(100, Duration::from_millis(10), None)
            .map_err(map_sqlite_error)?;
        drop(backup);
        drop(dst);
        if let Ok(f) = fs::File::open(&tmp)
            && let Err(err) = f.sync_all()
        {
            tracing::debug!(error = %err, "backup fsync failed");
        }
        fs::rename(&tmp, destination).map_err(|_| {
            if let Err(err) = fs::remove_file(&tmp) {
                tracing::debug!(error = %err, "cleanup temp backup failed");
            }
            ContextError::denied("failed to finalize backup file")
        })?;
        set_private_file_mode(destination)?;
        Ok(())
    }

    pub fn verify_integrity(&self) -> Result<(), ContextError> {
        verify_connection_integrity(&self.conn)
    }
}

pub fn restore_verified_backup(
    backup_path: &Path,
    target_db_path: &Path,
    expected_workspace_id: &WorkspaceId,
    now_ms: i64,
) -> Result<StoreEpoch, ContextError> {
    let parent = target_db_path
        .parent()
        .ok_or_else(|| ContextError::invalid("invalid target db path"))?;
    ensure_private_dir(parent)?;

    let nonce = generate_opaque_id("rst", 6)?;
    let staged = parent.join(format!("restore.{nonce}.sqlite"));
    fs::copy(backup_path, &staged).map_err(|_| ContextError::denied("failed to stage backup"))?;
    set_private_file_mode(&staged)?;

    let new_epoch = StoreEpoch::generate()?;
    let result = validate_and_rotate_staged(&staged, expected_workspace_id, &new_epoch, now_ms);
    if let Err(err) = result {
        remove_sqlite_all(&staged);
        return Err(err);
    }

    // Atomically replace target_db_path without deleting the live DB first, then clean stale WAL/SHM sidecars.
    fs::rename(&staged, target_db_path).map_err(|_| {
        remove_sqlite_all(&staged);
        ContextError::denied("failed to replace database on restore")
    })?;
    remove_wal_shm_sidecars(target_db_path);
    set_private_file_mode(target_db_path)?;
    Ok(new_epoch)
}

pub fn quarantine_corrupt_db(db_path: &Path) -> Result<PathBuf, ContextError> {
    let parent = db_path
        .parent()
        .ok_or_else(|| ContextError::invalid("invalid db path"))?;
    let nonce = generate_opaque_id("corrupt", 6)?;
    let dest = parent.join(format!("quarantine.{nonce}.sqlite"));
    fs::rename(db_path, &dest)
        .map_err(|_| ContextError::denied("failed to quarantine corrupt database"))?;
    let base = db_path.as_os_str().to_string_lossy();
    remove_if_exists(Path::new(&format!("{base}-wal")));
    remove_if_exists(Path::new(&format!("{base}-shm")));
    Ok(dest)
}

pub fn delete_workspace_storage(workspace_dir: &Path) -> Result<(), ContextError> {
    if !workspace_dir.exists() {
        return Ok(());
    }
    fs::remove_dir_all(workspace_dir)
        .map_err(|_| ContextError::denied("failed to remove workspace storage"))
}

fn validate_and_rotate_staged(
    staged: &Path,
    expected_workspace_id: &WorkspaceId,
    new_epoch: &StoreEpoch,
    now_ms: i64,
) -> Result<(), ContextError> {
    let mut conn = Connection::open_with_flags(
        staged,
        OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(map_sqlite_error)?;
    configure_connection(&conn, false)?;
    let ver = read_user_version(&conn)?;
    if ver <= 0 || ver > CURRENT_SCHEMA_VERSION {
        return Err(ContextError::incompatible(
            "backup schema version incompatible with app",
        ));
    }
    verify_connection_integrity(&conn)?;
    let ws = read_workspace_state(&conn)?;
    if &ws.id != expected_workspace_id {
        return Err(ContextError::incompatible(
            "backup workspace id does not match target workspace",
        ));
    }
    let tx = conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(map_sqlite_error)?;
    tx.execute(
        "UPDATE workspace SET store_epoch=?1, policy_epoch=policy_epoch+1 WHERE singleton=1",
        rusqlite::params![new_epoch.as_str()],
    )
    .map_err(map_sqlite_error)?;
    tx.execute(
        "UPDATE grant_binding SET revoked_ms=?1 WHERE revoked_ms IS NULL",
        rusqlite::params![now_ms],
    )
    .map_err(map_sqlite_error)?;
    tx.commit().map_err(map_sqlite_error)?;
    Ok(())
}

fn verify_connection_integrity(conn: &Connection) -> Result<(), ContextError> {
    let integrity: String = conn
        .query_row("PRAGMA integrity_check;", [], |r| r.get(0))
        .map_err(map_sqlite_error)?;
    if integrity != "ok" {
        return Err(ContextError::incompatible("sqlite integrity check failed"));
    }
    let mut stmt = conn
        .prepare("PRAGMA foreign_key_check;")
        .map_err(map_sqlite_error)?;
    let mut rows = stmt.query([]).map_err(map_sqlite_error)?;
    if rows.next().map_err(map_sqlite_error)?.is_some() {
        return Err(ContextError::incompatible(
            "sqlite foreign key check failed",
        ));
    }
    Ok(())
}

fn remove_sqlite_all(db_path: &Path) {
    remove_if_exists(db_path);
    remove_wal_shm_sidecars(db_path);
}

fn remove_wal_shm_sidecars(db_path: &Path) {
    let base = db_path.as_os_str().to_string_lossy();
    remove_if_exists(Path::new(&format!("{base}-wal")));
    remove_if_exists(Path::new(&format!("{base}-shm")));
}

fn remove_if_exists(path: &Path) {
    if path.exists()
        && let Err(err) = fs::remove_file(path)
    {
        tracing::debug!(error = %err, "failed to remove sqlite sidecar");
    }
}
