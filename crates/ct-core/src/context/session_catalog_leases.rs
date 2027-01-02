use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use rusqlite::{OptionalExtension, Transaction, params};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{ContextSessionId, WorkspaceId, generate_opaque_id};
use crate::context::policy::ContextClock;
use crate::context::session_catalog::WorkspaceSessionCatalog;

pub const CLI_LEASE_STALE_MS: i64 = 5 * 60 * 1000;

pub struct SessionLeaseGuard {
    workspace_dir: PathBuf,
    workspace_id: WorkspaceId,
    lease_id: String,
    session_id: ContextSessionId,
    released: bool,
}

impl SessionLeaseGuard {
    pub fn session_id(&self) -> &ContextSessionId {
        &self.session_id
    }

    pub fn lease_id(&self) -> &str {
        &self.lease_id
    }

    pub fn release(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        if let Ok(mut cat) = WorkspaceSessionCatalog::open(
            &self.workspace_dir,
            self.workspace_id.clone(),
            ContextClock::System,
        ) && let Err(err) = cat.release_lease(&self.lease_id)
        {
            tracing::debug!(error = %err, "context session lease release failed");
        }
    }
}

impl Drop for SessionLeaseGuard {
    fn drop(&mut self) {
        self.release();
    }
}

impl WorkspaceSessionCatalog {
    pub fn acquire_lease(
        &mut self,
        session_id: &ContextSessionId,
        holder_kind: &str,
        holder_pid: u32,
        holder_key: &str,
        now_ms: i64,
    ) -> Result<SessionLeaseGuard, ContextError> {
        self.require_writable()?;
        let lease_id = generate_opaque_id("slease", 12)?;
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        prune_dead_leases_tx(&tx, now_ms)?;
        let lifecycle: Option<String> = tx
            .query_row(
                "SELECT lifecycle FROM context_session WHERE session_id = ?1",
                params![session_id.as_str()],
                |r| r.get(0),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        match lifecycle.as_deref() {
            Some("active") => {}
            Some(_) => {
                return Err(ContextError::denied(
                    "context session is deleting or deleted",
                ));
            }
            None => {
                return Err(ContextError::not_found("context session no longer exists"));
            }
        }
        tx.execute(
            "INSERT INTO session_lease(
                lease_id, session_id, holder_kind, holder_pid, holder_key,
                acquired_at_ms, heartbeat_ms
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
            params![
                lease_id,
                session_id.as_str(),
                holder_kind,
                i64::from(holder_pid),
                holder_key,
                now_ms,
            ],
        )
        .map_err(map_sqlite_error)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(SessionLeaseGuard {
            workspace_dir: self.workspace_dir.clone(),
            workspace_id: self.workspace_id.clone(),
            lease_id,
            session_id: session_id.clone(),
            released: false,
        })
    }

    pub fn release_lease(&mut self, lease_id: &str) -> Result<(), ContextError> {
        if self.is_read_only {
            return Ok(());
        }
        self.conn
            .execute(
                "DELETE FROM session_lease WHERE lease_id = ?1",
                params![lease_id],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    pub fn active_lease_counts(
        &mut self,
        now_ms: i64,
    ) -> Result<HashMap<ContextSessionId, usize>, ContextError> {
        let mut counts = HashMap::new();
        if !self.is_read_only {
            let tx = self
                .conn
                .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
                .map_err(map_sqlite_error)?;
            prune_dead_leases_tx(&tx, now_ms)?;
            tx.commit().map_err(map_sqlite_error)?;
        }
        let mut stmt = self
            .conn
            .prepare("SELECT session_id, COUNT(*) FROM session_lease GROUP BY session_id")
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
            .map_err(map_sqlite_error)?;
        for item in rows {
            let (raw_id, count) = item.map_err(map_sqlite_error)?;
            if let Ok(sid) = ContextSessionId::parse(raw_id) {
                counts.insert(sid, count.max(0) as usize);
            }
        }
        Ok(counts)
    }

    pub fn in_use_session_ids(
        &mut self,
        now_ms: i64,
    ) -> Result<HashSet<ContextSessionId>, ContextError> {
        let counts = self.active_lease_counts(now_ms)?;
        Ok(counts
            .into_iter()
            .filter_map(|(id, count)| (count > 0).then_some(id))
            .collect())
    }
}

pub(crate) fn prune_dead_leases_tx(tx: &Transaction<'_>, now_ms: i64) -> Result<(), ContextError> {
    let mut stmt = tx
        .prepare("SELECT lease_id, holder_kind, holder_pid, heartbeat_ms FROM session_lease")
        .map_err(map_sqlite_error)?;
    let leases: Vec<(String, String, u32, i64)> = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?.max(0) as u32,
                r.get::<_, i64>(3)?,
            ))
        })
        .map_err(map_sqlite_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(map_sqlite_error)?;
    drop(stmt);
    if leases.is_empty() {
        return Ok(());
    }
    let self_pid = std::process::id();
    let other_pids: Vec<Pid> = leases
        .iter()
        .map(|(_, _, pid, _)| *pid)
        .filter(|pid| *pid != 0 && *pid != self_pid)
        .map(Pid::from_u32)
        .collect();
    let mut sys = System::new().ok();
    if let Some(ref mut s) = sys
        && !other_pids.is_empty()
    {
        s.refresh_processes_specifics(
            ProcessesToUpdate::Some(&other_pids),
            true,
            ProcessRefreshKind::nothing(),
        );
    }
    for (lease_id, holder_kind, pid, heartbeat_ms) in leases {
        let is_cli = holder_kind.starts_with("cli_");
        let stale_cli = is_cli && now_ms.saturating_sub(heartbeat_ms) > CLI_LEASE_STALE_MS;
        let dead_pid = pid == 0
            || (pid != self_pid
                && sys
                    .as_ref()
                    .is_some_and(|s| s.process(Pid::from_u32(pid)).is_none()));
        if dead_pid || stale_cli {
            tx.execute(
                "DELETE FROM session_lease WHERE lease_id = ?1",
                params![lease_id],
            )
            .map_err(map_sqlite_error)?;
        }
    }
    Ok(())
}

pub(crate) fn active_lease_count_tx(
    tx: &Transaction<'_>,
    session_id: &ContextSessionId,
    exclude_app_worker: bool,
) -> Result<i64, ContextError> {
    let sql = if exclude_app_worker {
        "SELECT COUNT(*) FROM session_lease
         WHERE session_id = ?1 AND holder_kind != 'app_worker'"
    } else {
        "SELECT COUNT(*) FROM session_lease WHERE session_id = ?1"
    };
    tx.query_row(sql, params![session_id.as_str()], |r| r.get(0))
        .map_err(map_sqlite_error)
}
