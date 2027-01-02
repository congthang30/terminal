use rusqlite::{OptionalExtension, params};

use crate::context::error::{ContextError, map_sqlite_error};
use crate::context::identity::ContextSessionId;
use crate::context::session_catalog::{
    ContextSessionRecord, NativeConversationLink, WorkspaceSessionCatalog,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NativeSyncDecision {
    Allow,
    SkipDeleted,
    SkipOwnedByOther(ContextSessionId),
    SkipBeforeCutoff,
    SkipUnverifiedNoTimestamp,
}

impl WorkspaceSessionCatalog {
    pub fn lookup_native_link(
        &self,
        provider: &str,
        native_conv_id: &str,
    ) -> Result<Option<NativeConversationLink>, ContextError> {
        let row = self
            .conn
            .query_row(
                "SELECT provider, native_conv_id, session_id, is_deleted, linked_at_ms
                 FROM native_conversation_link
                 WHERE provider = ?1 AND native_conv_id = ?2",
                params![provider, native_conv_id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i32>(3)? != 0,
                        r.get::<_, i64>(4)?,
                    ))
                },
            )
            .optional()
            .map_err(map_sqlite_error)?;
        match row {
            Some((provider, native_conv_id, sid_raw, is_deleted, linked_at_ms)) => {
                let session_id = ContextSessionId::parse(sid_raw)?;
                Ok(Some(NativeConversationLink {
                    provider,
                    native_conv_id,
                    session_id,
                    is_deleted,
                    linked_at_ms,
                }))
            }
            None => Ok(None),
        }
    }

    pub fn bind_native_conversation(
        &mut self,
        provider: &str,
        native_conv_id: &str,
        session_id: &ContextSessionId,
        now_ms: i64,
    ) -> Result<(), ContextError> {
        if self.is_read_only {
            return Ok(());
        }
        self.conn
            .execute(
                "INSERT OR IGNORE INTO native_conversation_link(
                    provider, native_conv_id, session_id, is_deleted, linked_at_ms
                 ) VALUES (?1, ?2, ?3, 0, ?4)",
                params![provider, native_conv_id, session_id.as_str(), now_ms],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    pub fn mark_native_conversation_deleted(
        &mut self,
        provider: &str,
        native_conv_id: &str,
        session_id: &ContextSessionId,
        now_ms: i64,
    ) -> Result<(), ContextError> {
        if self.is_read_only {
            return Ok(());
        }
        self.conn
            .execute(
                "INSERT INTO native_conversation_link(
                    provider, native_conv_id, session_id, is_deleted, linked_at_ms
                 ) VALUES (?1, ?2, ?3, 1, ?4)
                 ON CONFLICT(provider, native_conv_id) DO UPDATE SET is_deleted = 1",
                params![provider, native_conv_id, session_id.as_str(), now_ms],
            )
            .map_err(map_sqlite_error)?;
        Ok(())
    }

    pub fn decide_native_sync_target(
        &self,
        provider: &str,
        native_conv_id: &str,
        target_session: &ContextSessionRecord,
        verified_session_binding: Option<&ContextSessionId>,
        conv_created_at_ms: Option<i64>,
    ) -> Result<NativeSyncDecision, ContextError> {
        if let Some(link) = self.lookup_native_link(provider, native_conv_id)? {
            if link.is_deleted {
                return Ok(NativeSyncDecision::SkipDeleted);
            }
            if link.session_id == target_session.session_id {
                return Ok(NativeSyncDecision::Allow);
            }
            return Ok(NativeSyncDecision::SkipOwnedByOther(link.session_id));
        }
        if target_session.is_legacy_default {
            return Ok(NativeSyncDecision::Allow);
        }
        if verified_session_binding == Some(&target_session.session_id) {
            return Ok(NativeSyncDecision::Allow);
        }
        match conv_created_at_ms {
            Some(created_ms) if created_ms >= target_session.created_at_ms => {
                Ok(NativeSyncDecision::Allow)
            }
            Some(_) => Ok(NativeSyncDecision::SkipBeforeCutoff),
            None => Ok(NativeSyncDecision::SkipUnverifiedNoTimestamp),
        }
    }
}
