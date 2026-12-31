use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::context::bootstrap_types::ConnectionVerificationLevel;
use crate::context::entry::{EntryKind, EntryRef, EntrySource};
use crate::context::identity::{
    AgentInstanceId, ConnectionId, ConversationKey, GrantId, ProviderId, ThreadId,
};
pub use crate::context::policy_auth::{
    AuthorizationMode, resolve_grant_policy, scope_allows_kind_write, validate_grant_active,
    validate_grant_creation,
};

pub const DEFAULT_GRANT_TTL_MS: i64 = 8 * 60 * 60 * 1000;
pub const DEFAULT_IDLE_TTL_MS: i64 = 30 * 60 * 1000;
pub const SINGLE_DOC_TTL_MS: i64 = 60 * 1000;
pub const DUPLICATE_WINDOW_MS: i64 = 5 * 60 * 1000;
pub const CURSOR_TTL_MS: i64 = 10 * 60 * 1000;

#[derive(Clone, Debug)]
pub enum ContextClock {
    System,
    Fake(Arc<AtomicI64>),
}

impl ContextClock {
    pub fn fake(initial_ms: i64) -> Self {
        Self::Fake(Arc::new(AtomicI64::new(initial_ms)))
    }

    pub fn now_ms(&self) -> i64 {
        match self {
            Self::System => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .and_then(|d| i64::try_from(d.as_millis()).ok())
                .unwrap_or(1),
            Self::Fake(slot) => slot.load(Ordering::SeqCst),
        }
    }

    pub fn advance_ms(&self, delta_ms: i64) {
        if let Self::Fake(slot) = self {
            slot.fetch_add(delta_ms, Ordering::SeqCst);
        }
    }
}

fn default_scope_verification_level() -> ConnectionVerificationLevel {
    ConnectionVerificationLevel::ConnectionVerified
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantScope {
    pub can_read_list: bool,
    pub can_read_metadata: bool,
    pub can_read_body: bool,
    pub allowed_write_kinds: Vec<EntryKind>,
    pub can_supersede_any: bool,
    pub single_doc_ref: Option<EntryRef>,
    pub single_doc_consumed: bool,
    #[serde(default = "default_scope_verification_level")]
    pub verification_level: ConnectionVerificationLevel,
}

impl GrantScope {
    pub fn read_write_all() -> Self {
        Self::read_write_at(ConnectionVerificationLevel::ConnectionVerified)
    }

    pub fn read_only() -> Self {
        Self::read_only_at(ConnectionVerificationLevel::ProcessVerified)
    }

    pub fn read_only_at(verification_level: ConnectionVerificationLevel) -> Self {
        Self {
            can_read_list: true,
            can_read_metadata: true,
            can_read_body: true,
            allowed_write_kinds: Vec::new(),
            can_supersede_any: false,
            single_doc_ref: None,
            single_doc_consumed: false,
            verification_level,
        }
    }

    pub fn read_write_at(verification_level: ConnectionVerificationLevel) -> Self {
        Self {
            can_read_list: true,
            can_read_metadata: true,
            can_read_body: true,
            allowed_write_kinds: EntryKind::all().to_vec(),
            can_supersede_any: false,
            single_doc_ref: None,
            single_doc_consumed: false,
            verification_level,
        }
    }

    pub fn single_document(entry_ref: EntryRef) -> Self {
        Self {
            can_read_list: true,
            can_read_metadata: true,
            can_read_body: true,
            allowed_write_kinds: Vec::new(),
            can_supersede_any: false,
            single_doc_ref: Some(entry_ref),
            single_doc_consumed: false,
            verification_level: ConnectionVerificationLevel::SingleDocApproved,
        }
    }

    pub fn allows_write(&self, kind: EntryKind) -> bool {
        scope_allows_kind_write(self, kind)
    }

    pub fn allows_read_ref(&self, entry_ref: &EntryRef) -> bool {
        if !self.can_read_body || self.verification_level == ConnectionVerificationLevel::Unknown {
            return false;
        }
        if let Some(pinned) = &self.single_doc_ref {
            return !self.single_doc_consumed && pinned == entry_ref;
        }
        true
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantBinding {
    pub id: GrantId,
    pub thread_id: ThreadId,
    pub principal: String,
    pub instance_id: AgentInstanceId,
    pub connection_id: ConnectionId,
    pub conversation_key: Option<ConversationKey>,
    pub binding_epoch: i64,
    pub policy_epoch: i64,
    pub scope: GrantScope,
    pub expires_ms: i64,
    pub revoked_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ActorKind {
    HumanUi {
        author_label: String,
    },
    BoundAgent {
        grant_id: GrantId,
        principal: String,
        author_label: String,
        provider: Option<ProviderId>,
        connection_id: ConnectionId,
        conversation_key: Option<ConversationKey>,
        source: EntrySource,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actor {
    pub kind: ActorKind,
}

impl Actor {
    pub fn human(author_label: impl Into<String>) -> Self {
        Self {
            kind: ActorKind::HumanUi {
                author_label: author_label.into(),
            },
        }
    }

    pub fn bound_agent(
        grant_id: GrantId,
        principal: impl Into<String>,
        author_label: impl Into<String>,
        provider: Option<ProviderId>,
        connection_id: ConnectionId,
        conversation_key: Option<ConversationKey>,
        source: EntrySource,
    ) -> Self {
        Self {
            kind: ActorKind::BoundAgent {
                grant_id,
                principal: principal.into(),
                author_label: author_label.into(),
                provider,
                connection_id,
                conversation_key,
                source,
            },
        }
    }

    pub fn principal(&self) -> &str {
        match &self.kind {
            ActorKind::HumanUi { .. } => "human-ui",
            ActorKind::BoundAgent { principal, .. } => principal,
        }
    }

    pub fn author_label(&self) -> &str {
        match &self.kind {
            ActorKind::HumanUi { author_label } => author_label,
            ActorKind::BoundAgent { author_label, .. } => author_label,
        }
    }

    pub fn provider(&self) -> Option<&ProviderId> {
        match &self.kind {
            ActorKind::HumanUi { .. } => None,
            ActorKind::BoundAgent { provider, .. } => provider.as_ref(),
        }
    }

    pub fn source(&self) -> EntrySource {
        match &self.kind {
            ActorKind::HumanUi { .. } => EntrySource::Manual,
            ActorKind::BoundAgent { source, .. } => *source,
        }
    }

    pub fn is_human(&self) -> bool {
        matches!(self.kind, ActorKind::HumanUi { .. })
    }
}

pub fn is_visible_to_actor(audience_principals: Option<&[String]>, actor: &Actor) -> bool {
    if actor.is_human() {
        return true;
    }
    let Some(allowed) = audience_principals else {
        return true;
    };
    allowed.iter().any(|p| p == actor.principal())
}

pub fn can_supersede_entry(owner_principal: &str, scope: &GrantScope, actor: &Actor) -> bool {
    actor.is_human() || scope.can_supersede_any || owner_principal == actor.principal()
}
