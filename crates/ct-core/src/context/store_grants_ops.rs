use rusqlite::TransactionBehavior;

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{ConversationKey, GrantId};
use crate::context::policy::{GrantBinding, validate_grant_creation};
use crate::context::store::{
    ContextStore, allocate_revision_tx, emit_notice_tx, read_workspace_state,
};
use crate::context::store_grants::CreateGrantInput;

impl ContextStore {
    pub fn replace_grants_and_grant_access(
        &mut self,
        revoke_ids: &[GrantId],
        input: CreateGrantInput,
    ) -> Result<GrantBinding, ContextError> {
        if input.ttl_ms <= 0 {
            return Err(ContextError::invalid("grant ttl must be positive"));
        }
        validate_grant_creation(&input.scope, input.conversation_key.as_ref())?;
        let now_ms = self.now_ms();
        let grant_id = GrantId::generate()?;
        let scope_json = serde_json::to_string(&input.scope)
            .map_err(|_| ContextError::invalid("scope encode failed"))?;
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
                rusqlite::params![input.thread_id.as_str()],
                |r| r.get(0),
            )
            .map_err(|_| ContextError::not_found("thread not found"))?;
        if archived != 0 {
            return Err(ContextError::denied(
                "cannot grant access to archived thread",
            ));
        }

        let rev = allocate_revision_tx(&tx)?;
        let mut ordinal: i64 = 0;
        for old_id in revoke_ids {
            let old_tid: Option<String> = tx
                .query_row(
                    "SELECT thread_id FROM grant_binding WHERE id=?1 AND revoked_ms IS NULL",
                    rusqlite::params![old_id.as_str()],
                    |r| r.get(0),
                )
                .ok();
            if let Some(tid) = old_tid {
                tx.execute(
                    "UPDATE grant_binding SET revoked_ms=?1 WHERE id=?2 AND revoked_ms IS NULL",
                    rusqlite::params![now_ms, old_id.as_str()],
                )
                .map_err(map_sqlite_error)?;
                tx.execute(
                    "UPDATE thread SET last_changed_revision=?1 WHERE id=?2",
                    rusqlite::params![rev, tid],
                )
                .map_err(map_sqlite_error)?;
                emit_notice_tx(
                    &tx,
                    rev,
                    ordinal,
                    Some(&tid),
                    old_id.as_str(),
                    "grant_revoked",
                )?;
                ordinal += 1;
            }
        }

        let next_epoch: i64 = tx
            .query_row(
                "SELECT COALESCE(MAX(binding_epoch), 0) + 1 FROM grant_binding WHERE instance_id=?1",
                rusqlite::params![input.instance_id.as_str()],
                |r| r.get(0),
            )
            .map_err(map_sqlite_error)?;
        let expires_ms = now_ms.saturating_add(input.ttl_ms);
        tx.execute(
            "INSERT INTO grant_binding(
               id,thread_id,principal,instance_id,connection_id,conversation_key,
               binding_epoch,policy_epoch,scope_json,expires_ms,revoked_ms
             ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,NULL)",
            rusqlite::params![
                grant_id.as_str(),
                input.thread_id.as_str(),
                input.principal,
                input.instance_id.as_str(),
                input.connection_id.as_str(),
                input.conversation_key.as_ref().map(ConversationKey::as_str),
                next_epoch,
                ws.policy_epoch,
                scope_json,
                expires_ms,
            ],
        )
        .map_err(map_sqlite_error)?;
        tx.execute(
            "UPDATE thread SET last_changed_revision=?1 WHERE id=?2",
            rusqlite::params![rev, input.thread_id.as_str()],
        )
        .map_err(map_sqlite_error)?;
        emit_notice_tx(
            &tx,
            rev,
            ordinal,
            Some(input.thread_id.as_str()),
            grant_id.as_str(),
            "grant_created",
        )?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(GrantBinding {
            id: grant_id,
            thread_id: input.thread_id,
            principal: input.principal,
            instance_id: input.instance_id,
            connection_id: input.connection_id,
            conversation_key: input.conversation_key,
            binding_epoch: next_epoch,
            policy_epoch: ws.policy_epoch,
            scope: input.scope,
            expires_ms,
            revoked_ms: None,
        })
    }

    pub fn revoke_grants_batch(&mut self, grant_ids: &[GrantId]) -> Result<usize, ContextError> {
        if grant_ids.is_empty() {
            return Ok(0);
        }
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let mut to_revoke = Vec::new();
        for gid in grant_ids {
            let tid: Option<String> = tx
                .query_row(
                    "SELECT thread_id FROM grant_binding WHERE id=?1 AND revoked_ms IS NULL",
                    rusqlite::params![gid.as_str()],
                    |r| r.get(0),
                )
                .ok();
            if let Some(tid) = tid {
                to_revoke.push((gid, tid));
            }
        }
        if to_revoke.is_empty() {
            tx.commit().map_err(map_sqlite_error)?;
            return Ok(0);
        }
        let rev = allocate_revision_tx(&tx)?;
        for (ordinal, (gid, tid)) in (0_i64..).zip(to_revoke.iter()) {
            tx.execute(
                "UPDATE grant_binding SET revoked_ms=?1 WHERE id=?2 AND revoked_ms IS NULL",
                rusqlite::params![now_ms, gid.as_str()],
            )
            .map_err(map_sqlite_error)?;
            tx.execute(
                "UPDATE thread SET last_changed_revision=?1 WHERE id=?2",
                rusqlite::params![rev, tid],
            )
            .map_err(map_sqlite_error)?;
            emit_notice_tx(&tx, rev, ordinal, Some(tid), gid.as_str(), "grant_revoked")?;
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(to_revoke.len())
    }
}
