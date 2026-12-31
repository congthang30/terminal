use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::generate_opaque_id;
use crate::context::{AgentInstanceId, ContextStore, ProviderId, SessionId, WorkspaceId};
use crate::shared_runtime::compiler::CompiledContextPackage;
use crate::shared_runtime::event_store::append_runtime_event_tx;
use crate::shared_runtime::events::{AppendRuntimeEvent, EventVisibility};
use crate::shared_runtime::providers::{DeliveryMethod, DeliveryState};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordDeliveryInput {
    pub session_id: Option<SessionId>,
    pub instance_id: AgentInstanceId,
    pub provider_id: ProviderId,
    pub delivery_method: DeliveryMethod,
    pub context_revision: i64,
    pub delivery_state: DeliveryState,
    pub token_estimate: usize,
    pub source_refs: Vec<String>,
    pub delivered_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextDeliveryRecord {
    pub delivery_id: String,
    pub workspace_id: WorkspaceId,
    pub session_id: Option<SessionId>,
    pub instance_id: AgentInstanceId,
    pub provider_id: ProviderId,
    pub delivery_method: DeliveryMethod,
    pub context_revision: i64,
    pub delivery_state: DeliveryState,
    pub token_estimate: usize,
    pub source_refs: Vec<String>,
    pub delivered_ms: i64,
    pub updated_ms: i64,
}

impl ContextStore {
    pub fn record_context_delivery(
        &mut self,
        input: RecordDeliveryInput,
    ) -> Result<ContextDeliveryRecord, ContextError> {
        if input.context_revision < 0 || input.delivered_ms < 0 {
            return Err(ContextError::invalid("delivery record fields invalid"));
        }
        let delivery_id = generate_opaque_id("dlv", 10)?;
        let source_refs_json = serde_json::to_string(&input.source_refs)
            .map_err(|_| ContextError::invalid("source refs encode failed"))?;
        let ws = self.workspace_id().clone();
        let tx = self
            .conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        tx.execute(
            "INSERT INTO context_delivery(delivery_id,workspace_id,session_id,instance_id,provider_id,
             delivery_method,context_revision,delivery_state,token_estimate,source_refs_json,delivered_ms,updated_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)",
            rusqlite::params![
                delivery_id,
                ws.as_str(),
                input.session_id.as_ref().map(SessionId::as_str),
                input.instance_id.as_str(),
                input.provider_id.as_str(),
                input.delivery_method.as_str(),
                input.context_revision,
                input.delivery_state.as_str(),
                input.token_estimate as i64,
                source_refs_json,
                input.delivered_ms
            ],
        )
        .map_err(map_sqlite_error)?;
        if matches!(
            input.delivery_state,
            DeliveryState::Delivered | DeliveryState::Acknowledged
        ) {
            tx.execute(
                "UPDATE agent_instance SET last_delivered_revision=MAX(last_delivered_revision,?1),
                 last_seen_at=MAX(last_seen_at,?2) WHERE workspace_id=?3 AND instance_id=?4",
                rusqlite::params![
                    input.context_revision,
                    input.delivered_ms,
                    ws.as_str(),
                    input.instance_id.as_str()
                ],
            )
            .map_err(map_sqlite_error)?;
        }
        let payload = json!({
            "delivery_id": delivery_id,
            "instance_id": input.instance_id.as_str(),
            "provider_id": input.provider_id.as_str(),
            "method": input.delivery_method.as_str(),
            "state": input.delivery_state.as_str(),
            "context_revision": input.context_revision,
            "token_estimate": input.token_estimate,
        })
        .to_string();
        append_runtime_event_tx(
            &tx,
            &ws,
            AppendRuntimeEvent {
                aggregate_id: delivery_id.clone(),
                aggregate_revision: 1,
                actor_id: Some(input.instance_id.to_string()),
                session_id: input.session_id.clone(),
                event_type: "ContextDelivered".into(),
                schema_version: 1,
                occurred_at: input.delivered_ms,
                correlation_id: None,
                causation_id: None,
                idempotency_key: Some(format!("ctx-delivered:{delivery_id}")),
                payload_json: payload,
                visibility: EventVisibility::WorkspaceShared,
            },
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(ContextDeliveryRecord {
            delivery_id,
            workspace_id: ws,
            session_id: input.session_id,
            instance_id: input.instance_id,
            provider_id: input.provider_id,
            delivery_method: input.delivery_method,
            context_revision: input.context_revision,
            delivery_state: input.delivery_state,
            token_estimate: input.token_estimate,
            source_refs: input.source_refs,
            delivered_ms: input.delivered_ms,
            updated_ms: input.delivered_ms,
        })
    }

    pub fn update_delivery_state(
        &mut self,
        delivery_id: &str,
        new_state: DeliveryState,
        updated_ms: i64,
    ) -> Result<(), ContextError> {
        let updated = self
            .conn
            .execute(
                "UPDATE context_delivery SET delivery_state=?1,updated_ms=MAX(updated_ms,?2)
                 WHERE workspace_id=?3 AND delivery_id=?4",
                rusqlite::params![
                    new_state.as_str(),
                    updated_ms,
                    self.workspace_id().as_str(),
                    delivery_id
                ],
            )
            .map_err(map_sqlite_error)?;
        if updated != 1 {
            return Err(ContextError::not_found("delivery record not found"));
        }
        Ok(())
    }

    pub fn list_context_deliveries(
        &self,
        instance_id: Option<&AgentInstanceId>,
        limit: usize,
    ) -> Result<Vec<ContextDeliveryRecord>, ContextError> {
        let ws = self.workspace_id().clone();
        let cap = limit.clamp(1, 200) as i64;
        let mut stmt = self
            .conn
            .prepare(
                "SELECT delivery_id,session_id,instance_id,provider_id,delivery_method,
                 context_revision,delivery_state,token_estimate,source_refs_json,delivered_ms,updated_ms
                 FROM context_delivery WHERE workspace_id=?1
                 ORDER BY delivered_ms DESC LIMIT ?2",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map(rusqlite::params![ws.as_str(), cap], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, String>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, String>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, i64>(10)?,
                ))
            })
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for row in rows {
            let r = row.map_err(map_sqlite_error)?;
            if let Some(filter) = instance_id
                && r.2 != filter.as_str()
            {
                continue;
            }
            let refs: Vec<String> = serde_json::from_str(&r.8).unwrap_or_default();
            out.push(ContextDeliveryRecord {
                delivery_id: r.0,
                workspace_id: ws.clone(),
                session_id: r.1.map(SessionId::parse).transpose()?,
                instance_id: AgentInstanceId::parse(r.2)?,
                provider_id: ProviderId::parse(r.3)?,
                delivery_method: DeliveryMethod::parse(&r.4)?,
                context_revision: r.5,
                delivery_state: DeliveryState::parse(&r.6)?,
                token_estimate: usize::try_from(r.7.max(0)).unwrap_or(0),
                source_refs: refs,
                delivered_ms: r.9,
                updated_ms: r.10,
            });
        }
        Ok(out)
    }
}

pub fn format_provider_delivery(
    provider_id: &str,
    method: DeliveryMethod,
    pkg: &CompiledContextPackage,
) -> String {
    match (provider_id, method) {
        ("codex" | "claude", DeliveryMethod::BeforePromptHook) => json!({
            "hookSpecificOutput": {
                "hookEventName": "UserPromptSubmit",
                "additionalContext": pkg.rendered_text
            }
        })
        .to_string(),
        ("codex" | "claude", DeliveryMethod::SessionStartContext) => json!({
            "hookSpecificOutput": {
                "hookEventName": "SessionStart",
                "additionalContext": pkg.rendered_text
            }
        })
        .to_string(),
        ("gemini", DeliveryMethod::BeforePromptHook) => json!({
            "hookSpecificOutput": {
                "hookEventName": "BeforeAgent",
                "additionalContext": pkg.rendered_text
            }
        })
        .to_string(),
        _ => pkg.rendered_text.clone(),
    }
}
