use rusqlite::OptionalExtension;
use serde::{Deserialize, Serialize};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::generate_opaque_id;
use crate::context::{ContextStore, EventId, SessionId, WorkspaceId};
use crate::shared_runtime::events::{EventVisibility, RuntimeEventRecord};

pub const MAX_EVENT_REPLAY_BATCH: usize = 500;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeCheckpoint {
    pub workspace_id: WorkspaceId,
    pub consumer_id: String,
    pub last_sequence: i64,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FailedRuntimeEventRecord {
    pub failed_id: String,
    pub workspace_id: WorkspaceId,
    pub event_id: Option<EventId>,
    pub consumer_id: String,
    pub error_message: String,
    pub retry_count: i64,
    pub failed_ms: i64,
    pub resolved_ms: Option<i64>,
}

impl ContextStore {
    pub fn latest_runtime_event_sequence(&self) -> Result<i64, ContextError> {
        self.conn
            .query_row(
                "SELECT COALESCE(MAX(sequence_no),0) FROM runtime_event WHERE workspace_id=?1",
                [self.workspace_id().as_str()],
                |row| row.get(0),
            )
            .map_err(map_sqlite_error)
    }

    pub fn read_runtime_events_since(
        &self,
        after_sequence: i64,
        limit: usize,
        allowed_visibilities: Option<&[EventVisibility]>,
    ) -> Result<Vec<RuntimeEventRecord>, ContextError> {
        if after_sequence < 0 || limit == 0 || limit > MAX_EVENT_REPLAY_BATCH {
            return Err(ContextError::invalid("event replay parameters invalid"));
        }
        if matches!(allowed_visibilities, Some([])) {
            return Ok(Vec::new());
        }
        let ws = self.workspace_id().clone();
        let mut params: Vec<rusqlite::types::Value> = vec![
            rusqlite::types::Value::Text(ws.as_str().to_string()),
            rusqlite::types::Value::Integer(after_sequence),
        ];
        let sql = if let Some(allowed) = allowed_visibilities {
            let placeholders: Vec<String> = allowed
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    params.push(rusqlite::types::Value::Text(v.as_str().to_string()));
                    format!("?{}", i + 3)
                })
                .collect();
            let limit_idx = params.len() + 1;
            params.push(rusqlite::types::Value::Integer(limit as i64));
            format!(
                "SELECT event_id,sequence_no,aggregate_id,aggregate_revision,actor_id,session_id,
                 event_type,schema_version,occurred_ms,correlation_id,causation_id,idempotency_key,
                 payload_json,visibility
                 FROM runtime_event WHERE workspace_id=?1 AND sequence_no>?2
                 AND visibility IN ({}) ORDER BY sequence_no ASC LIMIT ?{limit_idx}",
                placeholders.join(",")
            )
        } else {
            params.push(rusqlite::types::Value::Integer(limit as i64));
            "SELECT event_id,sequence_no,aggregate_id,aggregate_revision,actor_id,session_id,
             event_type,schema_version,occurred_ms,correlation_id,causation_id,idempotency_key,
             payload_json,visibility
             FROM runtime_event WHERE workspace_id=?1 AND sequence_no>?2
             ORDER BY sequence_no ASC LIMIT ?3"
                .to_string()
        };
        let mut stmt = self.conn.prepare(&sql).map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(params), |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, i64>(7)?,
                    row.get::<_, i64>(8)?,
                    row.get::<_, Option<String>>(9)?,
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, Option<String>>(11)?,
                    row.get::<_, String>(12)?,
                    row.get::<_, String>(13)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
            let vis = parse_visibility(&r.13)?;
            out.push(RuntimeEventRecord {
                event_id: EventId::parse(r.0)?,
                workspace_id: ws.clone(),
                sequence: r.1,
                aggregate_id: r.2,
                aggregate_revision: r.3,
                actor_id: r.4,
                session_id: r.5.map(SessionId::parse).transpose()?,
                event_type: r.6,
                schema_version: r.7,
                occurred_at: r.8,
                correlation_id: r.9,
                causation_id: r.10,
                idempotency_key: r.11,
                payload_json: r.12,
                visibility: vis,
            });
        }
        Ok(out)
    }

    pub fn save_runtime_checkpoint(
        &mut self,
        consumer_id: &str,
        last_sequence: i64,
        updated_ms: i64,
    ) -> Result<RuntimeCheckpoint, ContextError> {
        if consumer_id.is_empty() || consumer_id.len() > 160 || last_sequence < 0 || updated_ms < 0
        {
            return Err(ContextError::invalid("checkpoint fields invalid"));
        }
        let ws = self.workspace_id().clone();
        self.conn
            .execute(
                "INSERT INTO runtime_checkpoint(workspace_id,consumer_id,last_sequence_no,updated_ms)
                 VALUES(?1,?2,?3,?4)
                 ON CONFLICT(workspace_id,consumer_id) DO UPDATE SET
                 last_sequence_no=MAX(runtime_checkpoint.last_sequence_no,excluded.last_sequence_no),
                 updated_ms=excluded.updated_ms",
                rusqlite::params![ws.as_str(), consumer_id, last_sequence, updated_ms],
            )
            .map_err(map_sqlite_error)?;
        self.get_runtime_checkpoint(consumer_id)?
            .ok_or_else(|| ContextError::not_found("checkpoint disappeared"))
    }

    pub fn get_runtime_checkpoint(
        &self,
        consumer_id: &str,
    ) -> Result<Option<RuntimeCheckpoint>, ContextError> {
        let ws = self.workspace_id().clone();
        let row = self
            .conn
            .query_row(
                "SELECT last_sequence_no,updated_ms FROM runtime_checkpoint
                 WHERE workspace_id=?1 AND consumer_id=?2",
                rusqlite::params![ws.as_str(), consumer_id],
                |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(map_sqlite_error)?;
        Ok(row.map(|(last_sequence, updated_ms)| RuntimeCheckpoint {
            workspace_id: ws,
            consumer_id: consumer_id.to_string(),
            last_sequence,
            updated_ms,
        }))
    }

    pub fn record_failed_runtime_event(
        &mut self,
        event_id: Option<&EventId>,
        consumer_id: &str,
        error_message: &str,
        failed_ms: i64,
    ) -> Result<FailedRuntimeEventRecord, ContextError> {
        if consumer_id.is_empty() || consumer_id.len() > 160 || failed_ms < 0 {
            return Err(ContextError::invalid("failed event parameters invalid"));
        }
        let truncated_msg: String = error_message.chars().take(1024).collect();
        let failed_id = generate_opaque_id("fevt", 10)?;
        let ws = self.workspace_id().clone();
        self.conn
            .execute(
                "INSERT INTO failed_runtime_event(failed_id,workspace_id,event_id,consumer_id,error_message,retry_count,failed_ms)
                 VALUES(?1,?2,?3,?4,?5,0,?6)",
                rusqlite::params![
                    failed_id,
                    ws.as_str(),
                    event_id.map(EventId::as_str),
                    consumer_id,
                    truncated_msg,
                    failed_ms
                ],
            )
            .map_err(map_sqlite_error)?;
        Ok(FailedRuntimeEventRecord {
            failed_id,
            workspace_id: ws,
            event_id: event_id.cloned(),
            consumer_id: consumer_id.to_string(),
            error_message: truncated_msg,
            retry_count: 0,
            failed_ms,
            resolved_ms: None,
        })
    }

    pub fn list_failed_runtime_events(
        &self,
        unresolved_only: bool,
        limit: usize,
    ) -> Result<Vec<FailedRuntimeEventRecord>, ContextError> {
        let sql = if unresolved_only {
            "SELECT failed_id,event_id,consumer_id,error_message,retry_count,failed_ms,resolved_ms
             FROM failed_runtime_event WHERE workspace_id=?1 AND resolved_ms IS NULL
             ORDER BY failed_ms DESC LIMIT ?2"
        } else {
            "SELECT failed_id,event_id,consumer_id,error_message,retry_count,failed_ms,resolved_ms
             FROM failed_runtime_event WHERE workspace_id=?1 ORDER BY failed_ms DESC LIMIT ?2"
        };
        let ws = self.workspace_id().clone();
        let mut stmt = self.conn.prepare(sql).map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![ws.as_str(), limit.min(200) as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
            out.push(FailedRuntimeEventRecord {
                failed_id: r.0,
                workspace_id: ws.clone(),
                event_id: r.1.map(EventId::parse).transpose()?,
                consumer_id: r.2,
                error_message: r.3,
                retry_count: r.4,
                failed_ms: r.5,
                resolved_ms: r.6,
            });
        }
        Ok(out)
    }
}

fn parse_visibility(raw: &str) -> Result<EventVisibility, ContextError> {
    match raw {
        "private" => Ok(EventVisibility::Private),
        "task_shared" => Ok(EventVisibility::TaskShared),
        "thread_shared" => Ok(EventVisibility::ThreadShared),
        "workspace_shared" => Ok(EventVisibility::WorkspaceShared),
        "full_conversation_shared" => Ok(EventVisibility::FullConversationShared),
        _ => Err(ContextError::incompatible(
            "stored event visibility invalid",
        )),
    }
}
