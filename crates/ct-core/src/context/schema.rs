use rusqlite::Connection;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::schema_ddl::{
    SCHEMA_V1_SQL, SCHEMA_V2_SQL, SCHEMA_V3_SQL, SCHEMA_V4_SQL, SCHEMA_V5_SQL,
};
use crate::context::schema_ddl_conversation::SCHEMA_V7_SQL;
use crate::context::schema_ddl_event::SCHEMA_V8_SQL;
use crate::context::schema_ddl_runtime::SCHEMA_V6_SQL;
use crate::context::schema_ddl_v9::SCHEMA_V9_SQL;
use crate::context::search_fts::backfill_fts_tx;
use crate::shared_runtime::conversations::backfill_conversation_fts_tx;

pub const MIN_SQLITE_VERSION_NUMBER: i32 = 3_051_003;
pub const SCHEMA_VERSION_V1: i32 = 1;
pub const SCHEMA_VERSION_V2: i32 = 2;
pub const SCHEMA_VERSION_V3: i32 = 3;
pub const SCHEMA_VERSION_V4: i32 = 4;
pub const SCHEMA_VERSION_V5: i32 = 5;
pub const SCHEMA_VERSION_V6: i32 = 6;
pub const SCHEMA_VERSION_V7: i32 = 7;
pub const SCHEMA_VERSION_V8: i32 = 8;
pub const SCHEMA_VERSION_V9: i32 = 9;
pub const CURRENT_SCHEMA_VERSION: i32 = SCHEMA_VERSION_V9;

pub fn sqlite_version_number() -> i32 {
    rusqlite::version_number()
}

pub fn sqlite_version_string() -> &'static str {
    rusqlite::version()
}

pub fn supports_wal_safely() -> bool {
    sqlite_version_number() >= MIN_SQLITE_VERSION_NUMBER
}

pub fn read_user_version(conn: &Connection) -> Result<i32, ContextError> {
    conn.query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(map_sqlite_error)
}

pub fn migrate_schema(
    conn: &mut Connection,
    allow_migrate: bool,
    workspace_id: &str,
    store_epoch: &str,
) -> Result<i32, ContextError> {
    let tx = conn
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(map_sqlite_error)?;
    let current: i32 = tx
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(map_sqlite_error)?;
    if current > CURRENT_SCHEMA_VERSION {
        return Err(ContextError::incompatible("database schema newer than app"));
    }
    if current == CURRENT_SCHEMA_VERSION {
        tx.commit().map_err(map_sqlite_error)?;
        return Ok(current);
    }
    if !allow_migrate {
        return Err(ContextError::incompatible("database migration required"));
    }
    apply_migrations_tx(&tx, current, workspace_id, store_epoch)?;
    tx.pragma_update(None, "user_version", CURRENT_SCHEMA_VERSION)
        .map_err(map_sqlite_error)?;
    tx.commit().map_err(map_sqlite_error)?;
    Ok(CURRENT_SCHEMA_VERSION)
}

fn apply_migrations_tx(
    tx: &rusqlite::Transaction<'_>,
    current: i32,
    workspace_id: &str,
    store_epoch: &str,
) -> Result<(), ContextError> {
    if current == 0 {
        tx.execute_batch(SCHEMA_V1_SQL).map_err(map_sqlite_error)?;
        tx.execute(
            "INSERT INTO workspace(singleton,id,store_epoch,policy_epoch,enabled,current_revision)
             VALUES(1,?1,?2,1,1,0)",
            rusqlite::params![workspace_id, store_epoch],
        )
        .map_err(map_sqlite_error)?;
    }
    if current < SCHEMA_VERSION_V2 {
        tx.execute_batch(SCHEMA_V2_SQL).map_err(map_sqlite_error)?;
    }
    if current < SCHEMA_VERSION_V3 {
        tx.execute_batch(SCHEMA_V3_SQL).map_err(map_sqlite_error)?;
    }
    if current < SCHEMA_VERSION_V4 {
        tx.execute_batch(SCHEMA_V4_SQL).map_err(map_sqlite_error)?;
        if current > 0 {
            let _ = backfill_fts_tx(tx)?;
        }
    }
    if current < SCHEMA_VERSION_V5 {
        tx.execute_batch(SCHEMA_V5_SQL).map_err(map_sqlite_error)?;
    }
    if current < SCHEMA_VERSION_V6 {
        tx.execute_batch(SCHEMA_V6_SQL).map_err(map_sqlite_error)?;
    }
    if current < SCHEMA_VERSION_V7 {
        tx.execute_batch(SCHEMA_V7_SQL).map_err(map_sqlite_error)?;
    }
    if current < SCHEMA_VERSION_V8 {
        tx.execute_batch(SCHEMA_V8_SQL).map_err(map_sqlite_error)?;
    }
    if current < SCHEMA_VERSION_V9 {
        tx.execute_batch(SCHEMA_V9_SQL).map_err(map_sqlite_error)?;
        if current > 0 {
            let _ = backfill_conversation_fts_tx(tx)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_sqlite_has_wal_reset_fix_and_v4_fts5() {
        assert!(
            supports_wal_safely(),
            "bundled sqlite {} must be >= 3.51.3 (WAL-reset fix)",
            sqlite_version_string()
        );
        let mut conn = match Connection::open_in_memory() {
            Ok(c) => c,
            Err(_) => return,
        };
        assert!(conn.execute_batch("PRAGMA foreign_keys=ON;").is_ok());
        let ver = migrate_schema(&mut conn, true, "ws_test", "se_test");
        assert_eq!(ver.ok(), Some(CURRENT_SCHEMA_VERSION));
    }
}
