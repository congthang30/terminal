use rusqlite::TransactionBehavior;
use serde::{Deserialize, Serialize};

use crate::context::bootstrap_types::ConnectionVerificationLevel;
use crate::context::entry::EntryKind;
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{
    AgentInstanceId, ConnectionId, ConversationKey, GrantId, ThreadId, WorkspaceId,
};
use crate::context::ingest::AutoPublishConsent;
use crate::context::policy::{GrantBinding, GrantScope};
use crate::context::store::{
    ContextStore, allocate_revision_tx, emit_notice_tx, read_workspace_state,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoPublishProviderPolicy {
    pub provider_id: String,
    pub enabled: bool,
    pub kill_switch_active: bool,
    pub allowed_versions: Vec<String>,
    pub thread_id: Option<ThreadId>,
    pub expected_conversation: Option<ConversationKey>,
    pub allowed_kind: EntryKind,
    pub grant_id: Option<GrantId>,
    pub connection_id: Option<ConnectionId>,
    pub expires_ms: i64,
    pub last_publish_ms: Option<i64>,
    pub last_publish_ref: Option<String>,
    pub last_reject_ms: Option<i64>,
    pub last_reject_reason: Option<String>,
    pub updated_revision: i64,
}

impl AutoPublishProviderPolicy {
    pub fn to_consent(&self, workspace_id: &WorkspaceId) -> Option<AutoPublishConsent> {
        Some(AutoPublishConsent {
            enabled: self.enabled,
            kill_switch_active: self.kill_switch_active,
            provider_id: self.provider_id.clone(),
            allowed_versions: self.allowed_versions.clone(),
            workspace_id: workspace_id.clone(),
            thread_id: self.thread_id.clone()?,
            expected_conversation: self.expected_conversation.clone()?,
            allowed_kind: self.allowed_kind,
            expires_ms: self.expires_ms,
        })
    }
}

impl ContextStore {
    #[allow(
        clippy::too_many_arguments,
        reason = "atomically issues conversation-verified hook grant and durable consent policy"
    )]
    pub fn issue_conversation_hook_grant(
        &mut self,
        provider_id: &str,
        thread_id: &ThreadId,
        conversation_key: ConversationKey,
        allowed_versions: Vec<String>,
        allowed_kind: EntryKind,
        ttl_ms: i64,
    ) -> Result<(GrantBinding, AutoPublishConsent), ContextError> {
        let norm = provider_id.trim().to_ascii_lowercase();
        if norm == "agy" {
            return Err(ContextError::incompatible(
                "Agy Level 3 auto-publish is UNSUPPORTED (Stop hook lacks verified final text)",
            ));
        }
        if !matches!(norm.as_str(), "codex" | "claude" | "gemini") {
            return Err(ContextError::invalid("unsupported auto-publish provider"));
        }
        if allowed_versions.is_empty() || allowed_versions.iter().any(|v| v.trim().is_empty()) {
            return Err(ContextError::invalid(
                "provider versions allowlist required",
            ));
        }
        if ttl_ms <= 0 {
            return Err(ContextError::invalid("auto-publish ttl must be positive"));
        }
        let now_ms = self.now_ms();
        let (grant_id, instance_id, connection_id) = (
            GrantId::generate()?,
            AgentInstanceId::generate()?,
            ConnectionId::generate()?,
        );
        let scope = GrantScope::read_write_at(ConnectionVerificationLevel::ConversationVerified);
        let scope_json = serde_json::to_string(&scope)
            .map_err(|_| ContextError::invalid("scope encode failed"))?;
        let versions_json = serde_json::to_string(&allowed_versions)
            .map_err(|_| ContextError::invalid("versions encode failed"))?;

        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let ws = read_workspace_state(&tx)?;
        if !ws.enabled {
            return Err(ContextError::denied("workspace shared context disabled"));
        }
        let archived: i32 = tx
            .query_row(
                "SELECT archived FROM thread WHERE id=?1",
                rusqlite::params![thread_id.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| ContextError::not_found("thread not found"))?;
        if archived != 0 {
            return Err(ContextError::denied(
                "cannot auto-publish to archived thread",
            ));
        }
        let prev_grant: Option<String> = tx
            .query_row(
                "SELECT grant_id FROM auto_publish_policy WHERE provider_id=?1",
                rusqlite::params![norm],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        let rev = allocate_revision_tx(&tx)?;
        let mut ord: i64 = 0;
        if let Some(old_gid) = prev_grant {
            tx.execute(
                "UPDATE grant_binding SET revoked_ms=?1 WHERE id=?2 AND revoked_ms IS NULL",
                rusqlite::params![now_ms, old_gid],
            )
            .map_err(map_sqlite_error)?;
            emit_notice_tx(&tx, rev, ord, None, &old_gid, "grant_revoked")?;
            ord += 1;
        }
        let expires_ms = now_ms.saturating_add(ttl_ms);
        tx.execute(
            "INSERT INTO grant_binding(id,thread_id,principal,instance_id,connection_id,conversation_key,binding_epoch,policy_epoch,scope_json,expires_ms,revoked_ms)
             VALUES(?1,?2,?3,?4,?5,?6,1,?7,?8,?9,NULL)",
            rusqlite::params![
                grant_id.as_str(),
                thread_id.as_str(),
                norm,
                instance_id.as_str(),
                connection_id.as_str(),
                conversation_key.as_str(),
                ws.policy_epoch,
                scope_json,
                expires_ms,
            ],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "INSERT INTO auto_publish_policy(provider_id,enabled,kill_switch_active,allowed_versions_json,thread_id,expected_conversation,allowed_kind,grant_id,connection_id,expires_ms,updated_revision)
             VALUES(?1,1,0,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(provider_id) DO UPDATE SET
               enabled=1, kill_switch_active=0, allowed_versions_json=excluded.allowed_versions_json,
               thread_id=excluded.thread_id, expected_conversation=excluded.expected_conversation,
               allowed_kind=excluded.allowed_kind, grant_id=excluded.grant_id,
               connection_id=excluded.connection_id, expires_ms=excluded.expires_ms,
               updated_revision=excluded.updated_revision",
            rusqlite::params![
                norm,
                versions_json,
                thread_id.as_str(),
                conversation_key.as_str(),
                allowed_kind.as_str(),
                grant_id.as_str(),
                connection_id.as_str(),
                expires_ms,
                rev,
            ],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            ord,
            Some(thread_id.as_str()),
            &norm,
            "auto_publish_enabled",
        )?;
        tx.commit().map_err(map_sqlite_error)?;

        let consent = AutoPublishConsent {
            enabled: true,
            kill_switch_active: false,
            provider_id: norm.clone(),
            allowed_versions,
            workspace_id: ws.id,
            thread_id: thread_id.clone(),
            expected_conversation: conversation_key.clone(),
            allowed_kind,
            expires_ms,
        };
        let grant = GrantBinding {
            id: grant_id,
            thread_id: thread_id.clone(),
            principal: norm,
            instance_id,
            connection_id,
            conversation_key: Some(conversation_key),
            binding_epoch: 1,
            policy_epoch: ws.policy_epoch,
            scope,
            expires_ms,
            revoked_ms: None,
        };
        Ok((grant, consent))
    }
}
