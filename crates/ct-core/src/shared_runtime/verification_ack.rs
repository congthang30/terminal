use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::generate_opaque_id;
use crate::context::{AgentInstanceId, ContextStore, WorkspaceId};
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};
use crate::shared_runtime::graph::ContextNodeKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AckValidationStatus {
    Valid,
    Warning,
    Invalid,
}

impl AckValidationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Valid => "valid",
            Self::Warning => "warning",
            Self::Invalid => "invalid",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordAcknowledgementInput {
    pub delivery_id: String,
    pub instance_id: AgentInstanceId,
    pub context_revision: i64,
    pub understood_objective: String,
    pub requirement_ids: Vec<String>,
    pub constraints: Vec<String>,
    pub intended_files: Vec<String>,
    pub missing_context: Vec<String>,
    pub acked_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextAcknowledgementRecord {
    pub ack_id: String,
    pub workspace_id: WorkspaceId,
    pub delivery_id: String,
    pub instance_id: AgentInstanceId,
    pub context_revision: i64,
    pub validation_status: AckValidationStatus,
    pub validation_issues: Vec<String>,
    pub acked_ms: i64,
}

impl ContextStore {
    pub fn record_context_acknowledgement(
        &mut self,
        input: RecordAcknowledgementInput,
    ) -> Result<ContextAcknowledgementRecord, ContextError> {
        if input.understood_objective.len() > 1024 || input.acked_ms < 0 {
            return Err(ContextError::invalid("acknowledgement fields invalid"));
        }
        let ws = self.workspace_state()?;
        let mut issues = Vec::new();
        if input.context_revision < ws.current_revision {
            issues.push(format!(
                "outdated context revision: acknowledged {} < current {}",
                input.context_revision, ws.current_revision
            ));
        }
        let req_nodes = self.list_authorized_nodes_by_kind(
            ContextNodeKind::Requirement,
            &input.instance_id,
            None,
            50,
        )?;
        for req in &req_nodes {
            if req.invalidated_ms.is_none()
                && !input.requirement_ids.iter().any(|id| id == &req.ref_id)
            {
                issues.push(format!("missing active requirement: {}", req.ref_id));
            }
        }
        let dec_nodes = self.list_authorized_nodes_by_kind(
            ContextNodeKind::Decision,
            &input.instance_id,
            None,
            50,
        )?;
        for dec in &dec_nodes {
            if dec.invalidated_ms.is_some()
                && input.requirement_ids.iter().any(|id| id == &dec.ref_id)
            {
                issues.push(format!("references superseded decision: {}", dec.ref_id));
            }
        }
        let status = if issues.is_empty() {
            AckValidationStatus::Valid
        } else if input.context_revision < ws.current_revision {
            AckValidationStatus::Invalid
        } else {
            AckValidationStatus::Warning
        };
        let ack_id = generate_opaque_id("ack", 10)?;
        let ws_id = self.workspace_id().clone();
        let req_json =
            serde_json::to_string(&input.requirement_ids).unwrap_or_else(|_| "[]".into());
        let con_json = serde_json::to_string(&input.constraints).unwrap_or_else(|_| "[]".into());
        let files_json =
            serde_json::to_string(&input.intended_files).unwrap_or_else(|_| "[]".into());
        let miss_json =
            serde_json::to_string(&input.missing_context).unwrap_or_else(|_| "[]".into());
        let issues_json = serde_json::to_string(&issues).unwrap_or_else(|_| "[]".into());
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        tx.execute(
            "INSERT INTO context_acknowledgement(ack_id,workspace_id,delivery_id,instance_id,
             context_revision,understood_objective,requirement_ids_json,constraints_json,
             intended_files_json,missing_context_json,validation_status,validation_issues_json,acked_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
            rusqlite::params![
                ack_id,
                ws_id.as_str(),
                input.delivery_id,
                input.instance_id.as_str(),
                input.context_revision,
                input.understood_objective,
                req_json,
                con_json,
                files_json,
                miss_json,
                status.as_str(),
                issues_json,
                input.acked_ms
            ],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE context_delivery SET delivery_state='acknowledged',updated_ms=MAX(updated_ms,?1)
             WHERE workspace_id=?2 AND delivery_id=?3",
            rusqlite::params![input.acked_ms, ws_id.as_str(), input.delivery_id],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE agent_instance SET last_delivered_revision=MAX(last_delivered_revision,?1),
             last_acknowledged_revision=MAX(last_acknowledged_revision,?1)
             WHERE workspace_id=?2 AND instance_id=?3",
            rusqlite::params![
                input.context_revision,
                ws_id.as_str(),
                input.instance_id.as_str()
            ],
        )
        .map_err(map_sqlite_error)?;
        append_runtime_event_tx(
            &tx,
            &ws_id,
            AppendRuntimeEvent {
                aggregate_id: ack_id.clone(),
                aggregate_revision: 1,
                actor_id: Some(input.instance_id.to_string()),
                session_id: None,
                event_type: "ContextAcknowledged".into(),
                schema_version: 1,
                occurred_at: input.acked_ms,
                correlation_id: Some(input.delivery_id.clone()),
                causation_id: None,
                idempotency_key: Some(format!("ctx-ack:{ack_id}")),
                payload_json: json!({
                    "ack_id": ack_id,
                    "delivery_id": input.delivery_id,
                    "status": status.as_str(),
                    "issue_count": issues.len(),
                })
                .to_string(),
                visibility: EventVisibility::WorkspaceShared,
            },
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(ContextAcknowledgementRecord {
            ack_id,
            workspace_id: ws_id,
            delivery_id: input.delivery_id,
            instance_id: input.instance_id,
            context_revision: input.context_revision,
            validation_status: status,
            validation_issues: issues,
            acked_ms: input.acked_ms,
        })
    }
}
