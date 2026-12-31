use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::{AgentInstanceId, ContextStore, ProviderId, SessionId, ThreadId, WorkspaceId};
use crate::shared_runtime::conversations::CaptureMethod;
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};
use crate::shared_runtime::sessions::{
    NativeIdentityStatus, RuntimeSessionRecord, StartSessionInput,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionVerificationEvidence {
    pub provider_id: ProviderId,
    pub provider_session_id: String,
    pub source_method: CaptureMethod,
    pub verified_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ForkSessionInput {
    pub parent_session_id: SessionId,
    pub new_session_id: SessionId,
    pub terminal_id: String,
    pub provider_session_id: Option<String>,
    pub started_at: i64,
}

impl ContextStore {
    pub fn verify_runtime_session(
        &mut self,
        session_id: &SessionId,
        evidence: SessionVerificationEvidence,
    ) -> Result<RuntimeSessionRecord, ContextError> {
        validate_evidence(&evidence)?;
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let (provider_id, instance_id, current_provider_session): (String, String, Option<String>) =
            tx.query_row(
                "SELECT provider_id,instance_id,provider_session_id FROM runtime_session
                 WHERE workspace_id=?1 AND session_id=?2 AND ended_at IS NULL",
                rusqlite::params![workspace_id.as_str(), session_id.as_str()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .map_err(map_sqlite_error)?;
        if provider_id != evidence.provider_id.as_str() {
            return Err(ContextError::denied(
                "verification evidence provider does not match session",
            ));
        }
        if let Some(existing_psid) = current_provider_session
            && existing_psid != evidence.provider_session_id
        {
            return Err(ContextError::conflict(
                "session already bound to a different provider session id",
            ));
        }
        tx.execute(
            "UPDATE runtime_session SET native_identity_status='verified',
             provider_session_id=?1,last_seen_at=MAX(last_seen_at,?2)
             WHERE workspace_id=?3 AND session_id=?4",
            rusqlite::params![
                evidence.provider_session_id,
                evidence.verified_at,
                workspace_id.as_str(),
                session_id.as_str()
            ],
        )
        .map_err(map_sqlite_error)?;
        let payload = serde_json::json!({
            "session_id": session_id.as_str(),
            "provider_id": evidence.provider_id.as_str(),
            "source_method": evidence.source_method,
        })
        .to_string();
        append_runtime_event_tx(
            &tx,
            &workspace_id,
            AppendRuntimeEvent {
                aggregate_id: session_id.to_string(),
                aggregate_revision: 1,
                actor_id: Some(instance_id),
                session_id: Some(session_id.clone()),
                event_type: "SessionVerified".into(),
                schema_version: 1,
                occurred_at: evidence.verified_at,
                correlation_id: None,
                causation_id: None,
                idempotency_key: Some(format!(
                    "session-verified:{}:{}",
                    session_id.as_str(),
                    evidence.provider_session_id
                )),
                payload_json: payload,
                visibility: EventVisibility::WorkspaceShared,
            },
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        self.get_runtime_session(session_id)
    }

    pub fn reject_runtime_session(
        &mut self,
        session_id: &SessionId,
        now_ms: i64,
    ) -> Result<RuntimeSessionRecord, ContextError> {
        let updated = self
            .conn
            .execute(
                "UPDATE runtime_session SET native_identity_status='rejected',last_seen_at=MAX(last_seen_at,?1)
                 WHERE workspace_id=?2 AND session_id=?3",
                rusqlite::params![now_ms, self.workspace_id().as_str(), session_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        if updated != 1 {
            return Err(ContextError::not_found("runtime session not found"));
        }
        self.get_runtime_session(session_id)
    }

    pub fn fork_runtime_session(
        &mut self,
        input: ForkSessionInput,
    ) -> Result<RuntimeSessionRecord, ContextError> {
        let parent = self.get_runtime_session(&input.parent_session_id)?;
        self.start_runtime_session(StartSessionInput {
            session_id: input.new_session_id,
            instance_id: parent.instance_id,
            provider_session_id: input.provider_session_id,
            terminal_id: input.terminal_id,
            parent_session_id: Some(parent.session_id),
            current_thread_id: parent.current_thread_id,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: input.started_at,
        })
    }

    pub fn list_runtime_sessions(
        &self,
        active_only: bool,
    ) -> Result<Vec<RuntimeSessionRecord>, ContextError> {
        let sql = if active_only {
            "SELECT workspace_id,session_id,instance_id,provider_id,provider_session_id,terminal_id,
             parent_session_id,current_thread_id,native_identity_status,started_at,last_seen_at,ended_at
             FROM runtime_session WHERE workspace_id=?1 AND ended_at IS NULL ORDER BY started_at DESC"
        } else {
            "SELECT workspace_id,session_id,instance_id,provider_id,provider_session_id,terminal_id,
             parent_session_id,current_thread_id,native_identity_status,started_at,last_seen_at,ended_at
             FROM runtime_session WHERE workspace_id=?1 ORDER BY started_at DESC"
        };
        let mut stmt = self.conn.prepare(sql).map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map([self.workspace_id().as_str()], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, i64>(9)?,
                    row.get::<_, i64>(10)?,
                    row.get::<_, Option<i64>>(11)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
            let status: NativeIdentityStatus = serde_json::from_str(&format!("\"{}\"", r.8))
                .map_err(|_| ContextError::invalid("stored session identity status invalid"))?;
            out.push(RuntimeSessionRecord {
                workspace_id: WorkspaceId::parse(r.0)?,
                session_id: SessionId::parse(r.1)?,
                instance_id: AgentInstanceId::parse(r.2)?,
                provider_id: ProviderId::parse(r.3)?,
                provider_session_id: r.4,
                terminal_id: r.5,
                parent_session_id: r.6.map(SessionId::parse).transpose()?,
                current_thread_id: r.7.map(ThreadId::parse).transpose()?,
                identity_status: status,
                started_at: r.9,
                last_seen_at: r.10,
                ended_at: r.11,
            });
        }
        Ok(out)
    }

    pub fn has_unrecorded_session_events(
        &self,
        provider_id: &ProviderId,
        session_id: &SessionId,
        event_ids: &[&str],
    ) -> Result<bool, ContextError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT 1 FROM capture_receipt WHERE provider_id=?1 AND session_id=?2 AND source_event_id=?3",
            )
            .map_err(map_sqlite_error)?;
        for eid in event_ids {
            let exists = stmt
                .query_row(
                    rusqlite::params![provider_id.as_str(), session_id.as_str(), eid],
                    |row| row.get::<_, i64>(0),
                )
                .optional()
                .map_err(map_sqlite_error)?;
            if exists.is_none() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    pub fn reopen_verified_native_session(
        &mut self,
        session_id: &SessionId,
        now_ms: i64,
    ) -> Result<bool, ContextError> {
        let updated = self
            .conn
            .execute(
                "UPDATE runtime_session SET ended_at=NULL,last_seen_at=MAX(last_seen_at,?1)
                 WHERE workspace_id=?2 AND session_id=?3 AND ended_at IS NOT NULL AND native_identity_status='verified'",
                rusqlite::params![now_ms, self.workspace_id().as_str(), session_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        Ok(updated == 1)
    }

    pub fn cleanup_orphan_sessions(
        &mut self,
        stale_before_ms: i64,
        now_ms: i64,
    ) -> Result<usize, ContextError> {
        if stale_before_ms < 0 || now_ms < stale_before_ms {
            return Err(ContextError::invalid("invalid orphan cleanup timestamps"));
        }
        let closed = self
            .conn
            .execute(
                "UPDATE runtime_session SET ended_at=?1,last_seen_at=MAX(last_seen_at,?1)
                 WHERE workspace_id=?2 AND ended_at IS NULL AND last_seen_at<?3",
                rusqlite::params![now_ms, self.workspace_id().as_str(), stale_before_ms],
            )
            .map_err(map_sqlite_error)?;
        Ok(closed)
    }
}

fn validate_evidence(evidence: &SessionVerificationEvidence) -> Result<(), ContextError> {
    if evidence.provider_session_id.is_empty()
        || evidence.provider_session_id.len() > 512
        || evidence.provider_session_id.chars().any(char::is_control)
        || evidence.verified_at < 0
    {
        return Err(ContextError::invalid(
            "session verification evidence is invalid",
        ));
    }
    if matches!(evidence.source_method, CaptureMethod::TerminalFallback) {
        return Err(ContextError::denied(
            "terminal fallback cannot verify native session identity",
        ));
    }
    Ok(())
}
