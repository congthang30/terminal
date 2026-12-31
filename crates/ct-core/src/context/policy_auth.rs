use crate::context::bootstrap_types::ConnectionVerificationLevel;
use crate::context::entry::{EntryKind, EntryRef, EntrySource};
use crate::context::error::ContextError;
use crate::context::identity::ConversationKey;
use crate::context::policy::{
    Actor, ActorKind, DEFAULT_GRANT_TTL_MS, DEFAULT_IDLE_TTL_MS, GrantBinding, GrantScope,
    SINGLE_DOC_TTL_MS,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuthorizationMode {
    ReadOnly,
    SingleDocument(EntryRef),
    ExplicitUserThreadWrite,
    ConversationBound(ConversationKey),
}

pub fn resolve_grant_policy(
    level: ConnectionVerificationLevel,
    mode: AuthorizationMode,
) -> Result<(GrantScope, Option<ConversationKey>, i64, bool), ContextError> {
    if level == ConnectionVerificationLevel::Unknown {
        return Err(ContextError::denied(
            "unknown verification level cannot receive a grant",
        ));
    }
    match mode {
        AuthorizationMode::SingleDocument(eref) => Ok((
            GrantScope::single_document(eref),
            None,
            SINGLE_DOC_TTL_MS,
            true,
        )),
        AuthorizationMode::ReadOnly => Ok((
            GrantScope::read_only_at(level),
            None,
            DEFAULT_IDLE_TTL_MS,
            true,
        )),
        AuthorizationMode::ExplicitUserThreadWrite => {
            if !matches!(
                level,
                ConnectionVerificationLevel::PaneVerified
                    | ConnectionVerificationLevel::ConnectionVerified
                    | ConnectionVerificationLevel::ConversationVerified
            ) {
                return Err(ContextError::denied(
                    "write scope requires verified pane, paired connection, or conversation",
                ));
            }
            Ok((
                GrantScope::read_write_at(level),
                None,
                DEFAULT_GRANT_TTL_MS,
                false,
            ))
        }
        AuthorizationMode::ConversationBound(conv_key) => Ok((
            GrantScope::read_write_at(ConnectionVerificationLevel::ConversationVerified),
            Some(conv_key),
            DEFAULT_GRANT_TTL_MS,
            false,
        )),
    }
}

pub fn validate_grant_creation(
    scope: &GrantScope,
    conversation_key: Option<&ConversationKey>,
) -> Result<(), ContextError> {
    if scope.verification_level == ConnectionVerificationLevel::Unknown {
        return Err(ContextError::denied(
            "cannot create grant with unknown verification level",
        ));
    }
    if scope.verification_level == ConnectionVerificationLevel::ProcessVerified
        && !scope.allowed_write_kinds.is_empty()
    {
        return Err(ContextError::denied(
            "process_verified grant cannot include write scope",
        ));
    }
    if scope.verification_level == ConnectionVerificationLevel::SingleDocApproved
        && (scope.single_doc_ref.is_none() || !scope.allowed_write_kinds.is_empty())
    {
        return Err(ContextError::denied(
            "single_doc grant must pin one document with read-only scope",
        ));
    }
    if scope.verification_level == ConnectionVerificationLevel::ConversationVerified
        && conversation_key.is_none()
    {
        return Err(ContextError::denied(
            "conversation_verified grant requires conversation_key",
        ));
    }
    Ok(())
}

pub fn validate_grant_active(
    grant: &GrantBinding,
    actor: &Actor,
    workspace_policy_epoch: i64,
    now_ms: i64,
) -> Result<(), ContextError> {
    if grant.revoked_ms.is_some() {
        return Err(ContextError::denied("grant revoked"));
    }
    if grant.expires_ms <= now_ms {
        return Err(ContextError::denied("grant expired"));
    }
    if grant.policy_epoch != workspace_policy_epoch {
        return Err(ContextError::denied("policy epoch mismatch"));
    }
    if grant.scope.verification_level == ConnectionVerificationLevel::Unknown {
        return Err(ContextError::denied("unverified grant denied"));
    }
    if grant.scope.single_doc_ref.is_some() && grant.scope.single_doc_consumed {
        return Err(ContextError::denied(
            "single-document grant already consumed",
        ));
    }
    let ActorKind::BoundAgent {
        principal,
        connection_id,
        conversation_key,
        source,
        ..
    } = &actor.kind
    else {
        return Ok(());
    };
    if grant.principal != *principal || grant.connection_id != *connection_id {
        return Err(ContextError::unbound("connection binding mismatch"));
    }
    if *source == EntrySource::Hook
        && (grant.conversation_key.is_none()
            || grant.scope.verification_level != ConnectionVerificationLevel::ConversationVerified)
    {
        return Err(ContextError::denied(
            "hook auto-publish requires conversation-verified grant",
        ));
    }
    if grant.scope.verification_level == ConnectionVerificationLevel::ConversationVerified
        && grant.conversation_key.is_none()
    {
        return Err(ContextError::denied(
            "conversation-verified grant missing conversation_key",
        ));
    }
    if let Some(expected_conv) = &grant.conversation_key
        && conversation_key.as_ref() != Some(expected_conv)
    {
        return Err(ContextError::denied("conversation proof mismatch"));
    }
    Ok(())
}

pub fn scope_allows_kind_write(scope: &GrantScope, kind: EntryKind) -> bool {
    !matches!(
        scope.verification_level,
        ConnectionVerificationLevel::Unknown
            | ConnectionVerificationLevel::ProcessVerified
            | ConnectionVerificationLevel::SingleDocApproved
    ) && scope.allowed_write_kinds.contains(&kind)
}
