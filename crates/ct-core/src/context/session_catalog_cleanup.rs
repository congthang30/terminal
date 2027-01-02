use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use rusqlite::{OptionalExtension, params};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::ContextSessionId;
use crate::context::session_catalog::{
    ContextSessionLifecycle, ContextSessionRecord, SessionCleanupReport, WorkspaceSessionCatalog,
};
use crate::context::session_catalog_leases::{active_lease_count_tx, prune_dead_leases_tx};
use crate::context::session_catalog_ops::row_to_session_record;

pub const DEFAULT_AUTO_CLEAN_DAYS: u32 = 3;
pub const MS_PER_DAY: i64 = 24 * 3600 * 1000;
pub const LEGACY_DEFAULT_GRACE_MS: i64 = 72 * 3600 * 1000;

pub fn is_session_expired(
    record: &ContextSessionRecord,
    auto_clean_days: u32,
    now_ms: i64,
) -> bool {
    if auto_clean_days == 0 {
        return false;
    }
    let ttl_ms = i64::from(auto_clean_days).saturating_mul(MS_PER_DAY);
    let idle_ms = now_ms.saturating_sub(record.last_active_at_ms);
    if idle_ms < ttl_ms {
        return false;
    }
    if record.is_legacy_default {
        let Some(left_ms) = record.left_active_at_ms else {
            return false;
        };
        if now_ms.saturating_sub(left_ms) < LEGACY_DEFAULT_GRACE_MS {
            return false;
        }
    }
    true
}

impl WorkspaceSessionCatalog {
    pub fn begin_delete_session(
        &mut self,
        session_id: &ContextSessionId,
        allow_early: bool,
        auto_clean_days: u32,
        now_ms: i64,
    ) -> Result<ContextSessionRecord, ContextError> {
        self.require_writable()?;
        let ws_id = self.workspace_id.clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        prune_dead_leases_tx(&tx, now_ms)?;
        let rec = tx
            .query_row(
                "SELECT session_id, name, db_path, is_legacy_default,
                        created_at_ms, last_active_at_ms, left_active_at_ms,
                        is_selected, is_pinned, lifecycle, last_error
                 FROM context_session WHERE session_id = ?1",
                params![session_id.as_str()],
                |row| row_to_session_record(row, &ws_id),
            )
            .optional()
            .map_err(map_sqlite_error)?
            .ok_or_else(|| ContextError::not_found("context session not found"))?;
        if rec.lifecycle == ContextSessionLifecycle::Active {
            validate_deletable(&tx, &rec, allow_early, auto_clean_days, now_ms)?;
        } else if active_lease_count_tx(&tx, session_id, false)? > 0 {
            return Err(ContextError::busy("context session is currently in use"));
        }
        tx.execute(
            "UPDATE context_session SET lifecycle = 'deleting', last_error = NULL
             WHERE session_id = ?1",
            params![session_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        // Preserve tombstones outside the session DB so native sync never re-imports deleted transcripts.
        tx.execute(
            "UPDATE native_conversation_link SET is_deleted = 1 WHERE session_id = ?1",
            params![session_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        tx.commit().map_err(map_sqlite_error)?;
        self.get_session(session_id)
    }

    pub fn finalize_delete_success(
        &mut self,
        session_id: &ContextSessionId,
    ) -> Result<(), ContextError> {
        self.require_writable()?;
        self.conn
            .execute(
                "DELETE FROM context_session WHERE session_id = ?1",
                params![session_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    pub fn mark_delete_failed(
        &mut self,
        session_id: &ContextSessionId,
        error_msg: &str,
    ) -> Result<(), ContextError> {
        self.require_writable()?;
        self.conn
            .execute(
                "UPDATE context_session SET lifecycle = 'delete_failed', last_error = ?1
                 WHERE session_id = ?2",
                params![error_msg, session_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    pub fn delete_session_now(
        &mut self,
        session_id: &ContextSessionId,
        allow_early: bool,
        auto_clean_days: u32,
        now_ms: i64,
    ) -> Result<(), ContextError> {
        let rec = self.begin_delete_session(session_id, allow_early, auto_clean_days, now_ms)?;
        match remove_session_db_files(&self.workspace_dir, &rec) {
            Ok(()) => self.finalize_delete_success(session_id),
            Err(err_msg) => {
                if let Err(mark_err) = self.mark_delete_failed(session_id, &err_msg) {
                    tracing::debug!(error = %mark_err, "failed recording delete_failed state");
                }
                Err(ContextError::invalid(err_msg))
            }
        }
    }

    pub fn clean_expired_sessions(
        &mut self,
        auto_clean_days: u32,
        now_ms: i64,
    ) -> Result<SessionCleanupReport, ContextError> {
        self.require_writable()?;
        let sessions = self.list_sessions()?;
        let mut report = SessionCleanupReport::default();
        for rec in sessions {
            let needs_retry = rec.lifecycle != ContextSessionLifecycle::Active;
            if !needs_retry {
                if rec.is_selected || rec.is_pinned {
                    report.skipped_protected += 1;
                    continue;
                }
                if !is_session_expired(&rec, auto_clean_days, now_ms) {
                    continue;
                }
            }
            match self.delete_session_now(&rec.session_id, needs_retry, auto_clean_days, now_ms) {
                Ok(()) => report.deleted_sessions.push(rec.session_id),
                Err(err)
                    if matches!(
                        err.code,
                        crate::context::ContextErrorCode::Busy
                            | crate::context::ContextErrorCode::Denied
                    ) =>
                {
                    report.skipped_protected += 1;
                }
                Err(err) => {
                    report.failed_sessions.push((rec.session_id, err.message));
                }
            }
        }
        Ok(report)
    }
}

fn validate_deletable(
    tx: &rusqlite::Transaction<'_>,
    rec: &ContextSessionRecord,
    allow_early: bool,
    auto_clean_days: u32,
    now_ms: i64,
) -> Result<(), ContextError> {
    if rec.is_selected {
        return Err(ContextError::denied(
            "cannot delete currently selected context session",
        ));
    }
    if rec.is_pinned {
        return Err(ContextError::denied("cannot delete pinned context session"));
    }
    if active_lease_count_tx(tx, &rec.session_id, false)? > 0 {
        return Err(ContextError::busy("context session is currently in use"));
    }
    if !allow_early && !is_session_expired(rec, auto_clean_days, now_ms) {
        return Err(ContextError::invalid("context session has not expired yet"));
    }
    Ok(())
}

pub fn remove_session_db_files(
    workspace_dir: &Path,
    rec: &ContextSessionRecord,
) -> Result<(), String> {
    let base = &rec.db_path;
    let raw = base.to_string_lossy();
    let targets = [
        base.clone(),
        PathBuf::from(format!("{raw}-wal")),
        PathBuf::from(format!("{raw}-shm")),
        PathBuf::from(format!("{raw}-journal")),
    ];
    for file in &targets {
        if let Err(err) = fs::remove_file(file)
            && err.kind() != ErrorKind::NotFound
        {
            return Err(format!("failed to remove {}: {err}", file.display()));
        }
    }
    if !rec.is_legacy_default {
        let expected_dir = workspace_dir.join("sessions").join(rec.session_id.as_str());
        if expected_dir.is_dir()
            && let Err(err) = fs::remove_dir(&expected_dir)
            && err.kind() != ErrorKind::NotFound
        {
            tracing::debug!(error = %err, dir = %expected_dir.display(), "non-empty session dir kept");
        }
    }
    Ok(())
}
