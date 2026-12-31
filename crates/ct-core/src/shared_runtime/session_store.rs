use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::{ContextStore, SessionId, WorkspaceId};
use crate::shared_runtime::sessions::ResumeSessionInput;
use crate::shared_runtime::sessions::{RuntimeSessionRecord, StartSessionInput};

impl ContextStore {
    pub fn start_runtime_session(
        &mut self,
        input: StartSessionInput,
    ) -> Result<RuntimeSessionRecord, ContextError> {
        validate_session(&input)?;
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let provider_id: String = tx
            .query_row(
                "SELECT a.provider_id FROM agent_instance i
                 JOIN agent_registry a ON a.agent_id=i.agent_id
                 WHERE i.workspace_id=?1 AND i.instance_id=?2",
                rusqlite::params![workspace_id.as_str(), input.instance_id.as_str()],
                |row| row.get(0),
            )
            .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE runtime_session SET ended_at=?1,last_seen_at=?1
             WHERE workspace_id=?2 AND instance_id=?3 AND ended_at IS NULL",
            rusqlite::params![
                input.started_at,
                workspace_id.as_str(),
                input.instance_id.as_str()
            ],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "INSERT INTO runtime_session(session_id,workspace_id,instance_id,provider_id,provider_session_id,
             terminal_id,parent_session_id,current_thread_id,native_identity_status,started_at,last_seen_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?10)",
            rusqlite::params![
                input.session_id.as_str(), workspace_id.as_str(), input.instance_id.as_str(), provider_id,
                input.provider_session_id, input.terminal_id, input.parent_session_id.as_ref().map(|id| id.as_str()),
                input.current_thread_id.as_ref().map(|id| id.as_str()), input.identity_status.as_str(), input.started_at
            ],
        )
        .map_err(map_session_insert_error)?;
        tx.execute(
            "UPDATE agent_instance SET last_seen_at=?1,runtime_status='active',terminal_id=?2
             WHERE workspace_id=?3 AND instance_id=?4",
            rusqlite::params![
                input.started_at,
                input.terminal_id,
                workspace_id.as_str(),
                input.instance_id.as_str()
            ],
        )
        .map_err(map_sqlite_error)?;
        let record = read_session(&tx, &workspace_id, &input.session_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(record)
    }

    pub fn end_runtime_session(
        &mut self,
        session_id: &crate::context::SessionId,
        ended_at: i64,
    ) -> Result<(), ContextError> {
        let updated = self
            .conn
            .execute(
                "UPDATE runtime_session SET ended_at=?1,last_seen_at=MAX(last_seen_at,?1)
                 WHERE session_id=?2 AND ended_at IS NULL AND ?1>=started_at",
                rusqlite::params![ended_at, session_id.as_str()],
            )
            .map_err(map_sqlite_error)?;
        if updated == 1 {
            Ok(())
        } else {
            Err(ContextError::conflict(
                "session missing, ended, or timestamp invalid",
            ))
        }
    }

    pub fn get_runtime_session(
        &self,
        session_id: &SessionId,
    ) -> Result<RuntimeSessionRecord, ContextError> {
        read_session(&self.conn, self.workspace_id(), session_id)
    }

    pub fn resume_runtime_session(
        &mut self,
        input: ResumeSessionInput,
    ) -> Result<RuntimeSessionRecord, ContextError> {
        if input.provider_session_id.is_empty()
            || input.provider_session_id.len() > 512
            || input.provider_session_id.chars().any(char::is_control)
            || input.terminal_id.is_empty()
            || input.terminal_id.len() > 160
            || input.resumed_at < 0
        {
            return Err(ContextError::invalid("session resume fields invalid"));
        }
        let workspace_id = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let session_id: SessionId = tx
            .query_row(
                "SELECT session_id FROM runtime_session
                 WHERE workspace_id=?1 AND instance_id=?2 AND provider_id=?3
                   AND provider_session_id=?4",
                rusqlite::params![
                    workspace_id.as_str(),
                    input.instance_id.as_str(),
                    input.provider_id.as_str(),
                    input.provider_session_id,
                ],
                |row| row.get::<_, String>(0),
            )
            .map_err(map_sqlite_error)
            .and_then(SessionId::parse)?;
        tx.execute(
            "UPDATE runtime_session SET terminal_id=?1,last_seen_at=?2,ended_at=NULL
             WHERE workspace_id=?3 AND session_id=?4",
            rusqlite::params![
                input.terminal_id,
                input.resumed_at,
                workspace_id.as_str(),
                session_id.as_str()
            ],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE agent_instance SET terminal_id=?1,last_seen_at=?2,runtime_status='active'
             WHERE workspace_id=?3 AND instance_id=?4",
            rusqlite::params![
                input.terminal_id,
                input.resumed_at,
                workspace_id.as_str(),
                input.instance_id.as_str()
            ],
        )
        .map_err(map_sqlite_error)?;
        let record = read_session(&tx, &workspace_id, &session_id)?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(record)
    }
}

fn read_session(
    conn: &rusqlite::Connection,
    workspace_id: &WorkspaceId,
    session_id: &crate::context::SessionId,
) -> Result<RuntimeSessionRecord, ContextError> {
    conn.query_row(
        "SELECT workspace_id,session_id,instance_id,provider_id,provider_session_id,terminal_id,
         parent_session_id,current_thread_id,native_identity_status,started_at,last_seen_at,ended_at
         FROM runtime_session WHERE workspace_id=?1 AND session_id=?2",
        rusqlite::params![workspace_id.as_str(), session_id.as_str()],
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get(4)?,
                row.get::<_, String>(5)?,
                row.get(6)?,
                row.get(7)?,
                row.get::<_, String>(8)?,
                row.get(9)?,
                row.get(10)?,
                row.get(11)?,
            ))
        },
    )
    .map_err(map_sqlite_error)
    .and_then(decode_session)
}

type RuntimeSessionRow = (
    String,
    String,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    Option<String>,
    String,
    i64,
    i64,
    Option<i64>,
);

fn decode_session(row: RuntimeSessionRow) -> Result<RuntimeSessionRecord, ContextError> {
    let identity_status = serde_json::from_str(&format!("\"{}\"", row.8))
        .map_err(|_| ContextError::invalid("stored session identity status invalid"))?;
    Ok(RuntimeSessionRecord {
        workspace_id: WorkspaceId::parse(row.0)?,
        session_id: SessionId::parse(row.1)?,
        instance_id: crate::context::AgentInstanceId::parse(row.2)?,
        provider_id: crate::context::ProviderId::parse(row.3)?,
        provider_session_id: row.4,
        terminal_id: row.5,
        parent_session_id: row.6.map(crate::context::SessionId::parse).transpose()?,
        current_thread_id: row.7.map(crate::context::ThreadId::parse).transpose()?,
        identity_status,
        started_at: row.9,
        last_seen_at: row.10,
        ended_at: row.11,
    })
}

fn validate_session(input: &StartSessionInput) -> Result<(), ContextError> {
    if input.identity_status == crate::shared_runtime::sessions::NativeIdentityStatus::Verified {
        return Err(ContextError::denied(
            "verified session identity requires provider adapter evidence",
        ));
    }
    if input.started_at < 0
        || input.terminal_id.is_empty()
        || input.terminal_id.len() > 160
        || input
            .provider_session_id
            .as_ref()
            .is_some_and(|id| id.is_empty() || id.len() > 512 || id.chars().any(char::is_control))
    {
        return Err(ContextError::invalid("session identity fields invalid"));
    }
    Ok(())
}

fn map_session_insert_error(error: rusqlite::Error) -> ContextError {
    match error {
        rusqlite::Error::SqliteFailure(code, _)
            if code.code == rusqlite::ErrorCode::ConstraintViolation =>
        {
            ContextError::conflict("session identity conflicts with existing workspace mapping")
        }
        other => map_sqlite_error(other),
    }
}
