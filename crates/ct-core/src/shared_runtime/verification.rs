use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::generate_opaque_id;
use crate::context::{ContextStore, ThreadId, WorkspaceId};
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceState {
    AgentReported,
    GitObserved,
    TestVerified,
    ReviewVerified,
    UserApproved,
    Unverified,
    Stale,
}

impl EvidenceState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AgentReported => "agent_reported",
            Self::GitObserved => "git_observed",
            Self::TestVerified => "test_verified",
            Self::ReviewVerified => "review_verified",
            Self::UserApproved => "user_approved",
            Self::Unverified => "unverified",
            Self::Stale => "stale",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, ContextError> {
        serde_json::from_str(&format!("\"{raw}\""))
            .map_err(|_| ContextError::incompatible("stored evidence state invalid"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordTestEvidenceInput {
    pub thread_id: Option<ThreadId>,
    pub command_label: String,
    pub exit_code: i32,
    pub git_head: Option<String>,
    pub tree_hash: Option<String>,
    pub summary: String,
    pub executed_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestEvidenceRecord {
    pub test_id: String,
    pub workspace_id: WorkspaceId,
    pub thread_id: Option<ThreadId>,
    pub command_label: String,
    pub exit_code: i32,
    pub git_head: Option<String>,
    pub tree_hash: Option<String>,
    pub summary: String,
    pub evidence_state: EvidenceState,
    pub executed_ms: i64,
    pub invalidated_ms: Option<i64>,
}

impl ContextStore {
    pub fn record_test_evidence(
        &mut self,
        input: RecordTestEvidenceInput,
    ) -> Result<TestEvidenceRecord, ContextError> {
        if input.command_label.is_empty()
            || input.command_label.len() > 256
            || input.summary.len() > 2048
            || input.executed_ms < 0
        {
            return Err(ContextError::invalid("test evidence fields invalid"));
        }
        let test_id = generate_opaque_id("tst", 10)?;
        let ws = self.workspace_id().clone();
        let state = if input.exit_code == 0 {
            EvidenceState::TestVerified
        } else {
            EvidenceState::AgentReported
        };
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        tx.execute(
            "INSERT INTO test_evidence(test_id,workspace_id,thread_id,command_label,exit_code,
             git_head,tree_hash,summary,evidence_state,executed_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            rusqlite::params![
                test_id,
                ws.as_str(),
                input.thread_id.as_ref().map(ThreadId::as_str),
                input.command_label,
                input.exit_code,
                input.git_head,
                input.tree_hash,
                input.summary,
                state.as_str(),
                input.executed_ms
            ],
        )
        .map_err(map_sqlite_error)?;
        let payload = json!({
            "test_id": test_id,
            "command_label": input.command_label,
            "exit_code": input.exit_code,
            "evidence_state": state.as_str(),
        })
        .to_string();
        append_runtime_event_tx(
            &tx,
            &ws,
            AppendRuntimeEvent {
                aggregate_id: test_id.clone(),
                aggregate_revision: 1,
                actor_id: None,
                session_id: None,
                event_type: "TestEvidenceRecorded".into(),
                schema_version: 1,
                occurred_at: input.executed_ms,
                correlation_id: None,
                causation_id: None,
                idempotency_key: Some(format!("test-evidence:{test_id}")),
                payload_json: payload,
                visibility: EventVisibility::WorkspaceShared,
            },
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(TestEvidenceRecord {
            test_id,
            workspace_id: ws,
            thread_id: input.thread_id,
            command_label: input.command_label,
            exit_code: input.exit_code,
            git_head: input.git_head,
            tree_hash: input.tree_hash,
            summary: input.summary,
            evidence_state: state,
            executed_ms: input.executed_ms,
            invalidated_ms: None,
        })
    }

    pub fn invalidate_stale_tests(
        &mut self,
        current_git_head: Option<&str>,
        current_tree_hash: &str,
        now_ms: i64,
    ) -> Result<usize, ContextError> {
        let updated = self
            .conn
            .execute(
                "UPDATE test_evidence SET evidence_state='stale',invalidated_ms=?1
                 WHERE workspace_id=?2 AND invalidated_ms IS NULL
                   AND ((tree_hash IS NOT NULL AND tree_hash!=?3)
                     OR (?4 IS NOT NULL AND git_head IS NOT NULL AND git_head!=?4))",
                rusqlite::params![
                    now_ms,
                    self.workspace_id().as_str(),
                    current_tree_hash,
                    current_git_head
                ],
            )
            .map_err(map_sqlite_error)?;
        Ok(updated)
    }

    pub fn list_test_evidence(
        &self,
        thread_id: Option<&ThreadId>,
        limit: usize,
    ) -> Result<Vec<TestEvidenceRecord>, ContextError> {
        let ws = self.workspace_id().clone();
        let mut stmt = self
            .conn
            .prepare(
                "SELECT test_id,thread_id,command_label,exit_code,git_head,tree_hash,summary,
                 evidence_state,executed_ms,invalidated_ms
                 FROM test_evidence WHERE workspace_id=?1 ORDER BY executed_ms DESC LIMIT ?2",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(
                rusqlite::params![ws.as_str(), limit.clamp(1, 200) as i64],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i32>(3)?,
                        r.get::<_, Option<String>>(4)?,
                        r.get::<_, Option<String>>(5)?,
                        r.get::<_, String>(6)?,
                        r.get::<_, String>(7)?,
                        r.get::<_, i64>(8)?,
                        r.get::<_, Option<i64>>(9)?,
                    ))
                },
            )
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
            if let Some(tid) = thread_id
                && r.1.as_deref() != Some(tid.as_str())
            {
                continue;
            }
            out.push(TestEvidenceRecord {
                test_id: r.0,
                workspace_id: ws.clone(),
                thread_id: r.1.map(ThreadId::parse).transpose()?,
                command_label: r.2,
                exit_code: r.3,
                git_head: r.4,
                tree_hash: r.5,
                summary: r.6,
                evidence_state: EvidenceState::parse(&r.7)?,
                executed_ms: r.8,
                invalidated_ms: r.9,
            });
        }
        Ok(out)
    }
}
