use rusqlite::TransactionBehavior;

use crate::context::entry::EntryKind;
use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::{ConnectionId, ConversationKey, GrantId, ThreadId};
use crate::context::store::{ContextStore, allocate_revision_tx, emit_notice_tx};
use crate::context::store_auto_publish::AutoPublishProviderPolicy;

impl ContextStore {
    pub fn set_auto_publish_kill_switch(
        &mut self,
        provider_id: Option<&str>,
        active: bool,
    ) -> Result<i64, ContextError> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let rev = allocate_revision_tx(&tx)?;
        let flag = i32::from(active);
        let targets: Vec<String> = match provider_id {
            Some(raw) => vec![raw.trim().to_ascii_lowercase()],
            None => vec!["codex".into(), "claude".into(), "gemini".into()],
        };
        for p in targets {
            tx.execute(
                "INSERT INTO auto_publish_policy(provider_id,enabled,kill_switch_active,allowed_versions_json,updated_revision)
                 VALUES(?1,0,?2,'[]',?3)
                 ON CONFLICT(provider_id) DO UPDATE SET
                   kill_switch_active=excluded.kill_switch_active, updated_revision=excluded.updated_revision",
                rusqlite::params![p, flag, rev],
            )
            .map_err(map_sqlite_error)?;
        }
        emit_notice_tx(&tx, rev, 0, None, "auto_publish", "kill_switch_updated")?;
        tx.commit().map_err(map_sqlite_error)?;
        Ok(rev)
    }

    pub fn revoke_auto_publish_policy(&mut self, provider_id: &str) -> Result<bool, ContextError> {
        let norm = provider_id.trim().to_ascii_lowercase();
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        let prev_grant: Option<String> = tx
            .query_row(
                "SELECT grant_id FROM auto_publish_policy WHERE provider_id=?1",
                rusqlite::params![norm],
                |r| r.get(0),
            )
            .ok()
            .flatten();
        let rev = allocate_revision_tx(&tx)?;
        if let Some(ref gid) = prev_grant {
            tx.execute(
                "UPDATE grant_binding SET revoked_ms=?1 WHERE id=?2 AND revoked_ms IS NULL",
                rusqlite::params![now_ms, gid],
            )
            .map_err(map_sqlite_error)?;
        }
        let changed = tx
            .execute(
                "UPDATE auto_publish_policy SET enabled=0, expected_conversation=NULL, grant_id=NULL, connection_id=NULL, updated_revision=?1 WHERE provider_id=?2",
                rusqlite::params![rev, norm],
            )
            .map_err(map_sqlite_error)?;
        if changed > 0 || prev_grant.is_some() {
            emit_notice_tx(&tx, rev, 0, None, &norm, "auto_publish_revoked")?;
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(changed > 0 || prev_grant.is_some())
    }

    pub fn record_auto_publish_outcome(
        &mut self,
        provider_id: &str,
        published_ref: Option<&str>,
        reject_reason: Option<&str>,
    ) -> Result<(), ContextError> {
        let norm = provider_id.trim().to_ascii_lowercase();
        let now_ms = self.now_ms();
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(map_sqlite_error)?;
        if let Some(pref) = published_ref {
            tx.execute(
                "UPDATE auto_publish_policy SET last_publish_ms=?1, last_publish_ref=?2 WHERE provider_id=?3",
                rusqlite::params![now_ms, pref, norm],
            )
            .map_err(map_sqlite_error)?;
        } else if let Some(reason) = reject_reason {
            tx.execute(
                "UPDATE auto_publish_policy SET last_reject_ms=?1, last_reject_reason=?2 WHERE provider_id=?3",
                rusqlite::params![now_ms, reason, norm],
            )
            .map_err(map_sqlite_error)?;
        }
        tx.commit().map_err(map_sqlite_error)?;
        Ok(())
    }

    pub fn get_auto_publish_policy(
        &self,
        provider_id: &str,
    ) -> Result<Option<AutoPublishProviderPolicy>, ContextError> {
        let norm = provider_id.trim().to_ascii_lowercase();
        Ok(self
            .list_auto_publish_policies()?
            .into_iter()
            .find(|p| p.provider_id == norm))
    }

    pub fn list_auto_publish_policies(
        &self,
    ) -> Result<Vec<AutoPublishProviderPolicy>, ContextError> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT provider_id,enabled,kill_switch_active,allowed_versions_json,thread_id,
                        expected_conversation,allowed_kind,grant_id,connection_id,expires_ms,
                        last_publish_ms,last_publish_ref,last_reject_ms,last_reject_reason,
                        updated_revision
                 FROM auto_publish_policy ORDER BY provider_id ASC",
            )
            .map_err(map_sqlite_error)?;
        let rows = stmt
            .query_map([], parse_policy_row)
            .map_err(map_sqlite_error)?;
        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(map_sqlite_error)??);
        }
        Ok(out)
    }
}

fn parse_policy_row(
    r: &rusqlite::Row<'_>,
) -> rusqlite::Result<Result<AutoPublishProviderPolicy, ContextError>> {
    let (provider_id, enabled, kill, vers_raw): (String, i32, i32, String) =
        (r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?);
    let (tid_raw, conv_raw, kind_raw): (Option<String>, Option<String>, String) =
        (r.get(4)?, r.get(5)?, r.get(6)?);
    let (gid_raw, cid_raw, expires_ms): (Option<String>, Option<String>, i64) =
        (r.get(7)?, r.get(8)?, r.get(9)?);
    let (lp_ms, lp_ref, lr_ms, lr_rsn, rev): (
        Option<i64>,
        Option<String>,
        Option<i64>,
        Option<String>,
        i64,
    ) = (r.get(10)?, r.get(11)?, r.get(12)?, r.get(13)?, r.get(14)?);
    Ok((|| -> Result<AutoPublishProviderPolicy, ContextError> {
        let allowed_versions: Vec<String> = serde_json::from_str(&vers_raw)
            .map_err(|_| ContextError::incompatible("corrupt auto_publish versions"))?;
        Ok(AutoPublishProviderPolicy {
            provider_id,
            enabled: enabled != 0,
            kill_switch_active: kill != 0,
            allowed_versions,
            thread_id: tid_raw.map(ThreadId::parse).transpose()?,
            expected_conversation: conv_raw.map(ConversationKey::parse).transpose()?,
            allowed_kind: EntryKind::parse_str(&kind_raw)?,
            grant_id: gid_raw.map(GrantId::parse).transpose()?,
            connection_id: cid_raw.map(ConnectionId::parse).transpose()?,
            expires_ms,
            last_publish_ms: lp_ms,
            last_publish_ref: lp_ref,
            last_reject_ms: lr_ms,
            last_reject_reason: lr_rsn,
            updated_revision: rev,
        })
    })())
}
