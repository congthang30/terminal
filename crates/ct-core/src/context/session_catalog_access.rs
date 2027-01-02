use std::path::{Path, PathBuf};

use crate::context::error::ContextError;
use crate::context::identity::{ContextSessionId, WorkspaceId};
use crate::context::policy::ContextClock;
use crate::context::session_catalog::{
    CATALOG_DB_FILENAME, ContextSessionLifecycle, WorkspaceSessionCatalog, session_id_from_db_path,
    workspace_dir_from_db_path,
};
use crate::context::session_catalog_leases::SessionLeaseGuard;

pub struct ExternalSessionAccess {
    pub session_id: ContextSessionId,
    workspace_dir: Option<PathBuf>,
    workspace_id: WorkspaceId,
    _lease: Option<SessionLeaseGuard>,
}

impl ExternalSessionAccess {
    pub fn touch_activity(&self, now_ms: i64) {
        let Some(ws_dir) = &self.workspace_dir else {
            return;
        };
        if let Ok(mut cat) =
            WorkspaceSessionCatalog::open(ws_dir, self.workspace_id.clone(), ContextClock::System)
            && let Err(err) = cat.touch_session_activity(&self.session_id, now_ms)
        {
            tracing::debug!(error = %err, "external session activity touch skipped");
        }
    }
}

pub fn acquire_external_session_access(
    db_path: &Path,
    workspace_id: &WorkspaceId,
    holder_kind: &str,
    explicit_session_id: Option<&ContextSessionId>,
) -> Result<ExternalSessionAccess, ContextError> {
    let fallback_sid = explicit_session_id
        .cloned()
        .unwrap_or_else(|| session_id_from_db_path(db_path));
    let Some(ws_dir) = workspace_dir_from_db_path(db_path) else {
        return Ok(ExternalSessionAccess {
            session_id: fallback_sid,
            workspace_dir: None,
            workspace_id: workspace_id.clone(),
            _lease: None,
        });
    };
    if !ws_dir.join(CATALOG_DB_FILENAME).is_file() {
        return Ok(ExternalSessionAccess {
            session_id: fallback_sid,
            workspace_dir: None,
            workspace_id: workspace_id.clone(),
            _lease: None,
        });
    }
    match WorkspaceSessionCatalog::open(&ws_dir, workspace_id.clone(), ContextClock::System) {
        Ok(mut cat) => {
            let sid = match explicit_session_id {
                Some(id) => id.clone(),
                None => cat
                    .find_session_by_db_path(db_path)?
                    .map(|r| r.session_id)
                    .unwrap_or(fallback_sid),
            };
            let now_ms = cat.now_ms();
            let key = format!("{holder_kind}:{}:{}", std::process::id(), sid.as_str());
            let lease = cat.acquire_lease(&sid, holder_kind, std::process::id(), &key, now_ms)?;
            Ok(ExternalSessionAccess {
                session_id: sid,
                workspace_dir: Some(ws_dir),
                workspace_id: workspace_id.clone(),
                _lease: Some(lease),
            })
        }
        Err(_) => verify_read_only_access(&ws_dir, db_path, workspace_id, explicit_session_id),
    }
}

fn verify_read_only_access(
    ws_dir: &Path,
    db_path: &Path,
    workspace_id: &WorkspaceId,
    explicit_session_id: Option<&ContextSessionId>,
) -> Result<ExternalSessionAccess, ContextError> {
    let cat = WorkspaceSessionCatalog::open_read_only(
        ws_dir,
        workspace_id.clone(),
        ContextClock::System,
    )?;
    let rec = match explicit_session_id {
        Some(id) => cat.get_session(id)?,
        None => cat
            .find_session_by_db_path(db_path)?
            .ok_or_else(|| ContextError::not_found("context session no longer exists"))?,
    };
    if rec.lifecycle != ContextSessionLifecycle::Active {
        return Err(ContextError::denied(
            "context session is deleting or deleted",
        ));
    }
    Ok(ExternalSessionAccess {
        session_id: rec.session_id,
        workspace_dir: None,
        workspace_id: workspace_id.clone(),
        _lease: None,
    })
}
