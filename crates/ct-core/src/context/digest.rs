use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::context::entry::{EntryDetails, EntryKind, EntryRef};
use crate::context::error::ContextError;
use crate::context::identity::{ConversationKey, OperationKey, ThreadId, WorkspaceId, encode_hex};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationNamespace {
    ProviderEvent,
    HostOp,
    AdapterLocal,
    ManualUi,
}

impl OperationNamespace {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProviderEvent => "provider_event",
            Self::HostOp => "host_op",
            Self::AdapterLocal => "adapter_local",
            Self::ManualUi => "manual_ui",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationIdentity {
    pub namespace: OperationNamespace,
    pub key: OperationKey,
}

impl OperationIdentity {
    pub fn mint_local() -> Result<Self, ContextError> {
        Ok(Self {
            namespace: OperationNamespace::AdapterLocal,
            key: OperationKey::generate()?,
        })
    }

    pub fn mint_manual() -> Result<Self, ContextError> {
        Ok(Self {
            namespace: OperationNamespace::ManualUi,
            key: OperationKey::generate()?,
        })
    }

    pub fn provider_event(key: OperationKey) -> Self {
        Self {
            namespace: OperationNamespace::ProviderEvent,
            key,
        }
    }

    pub fn host_op(key: OperationKey) -> Self {
        Self {
            namespace: OperationNamespace::HostOp,
            key,
        }
    }
}

pub struct CanonicalDigestInput<'a> {
    pub workspace_id: &'a WorkspaceId,
    pub thread_id: &'a ThreadId,
    pub principal: &'a str,
    pub conversation_key: Option<&'a ConversationKey>,
    pub task_id: Option<&'a str>,
    pub kind: EntryKind,
    pub parents: &'a [EntryRef],
    pub supersedes: Option<&'a EntryRef>,
    pub body: &'a str,
    pub title: Option<&'a str>,
    pub summary: Option<&'a str>,
    pub tags: &'a [String],
    pub details: Option<&'a EntryDetails>,
}

#[derive(Serialize)]
struct CanonicalPayload<'a> {
    v: u32,
    body: &'a str,
    conversation_key: Option<&'a str>,
    details: Option<&'a EntryDetails>,
    kind: &'a str,
    parents: Vec<&'a EntryRef>,
    principal: &'a str,
    summary: Option<&'a str>,
    supersedes: Option<&'a EntryRef>,
    tags: &'a [String],
    task_id: Option<&'a str>,
    thread_id: &'a str,
    title: Option<&'a str>,
    workspace_id: &'a str,
}

pub fn compute_canonical_digest(input: &CanonicalDigestInput<'_>) -> Result<String, ContextError> {
    let mut parents: Vec<&EntryRef> = input.parents.iter().collect();
    parents.sort();
    parents.dedup();
    let payload = CanonicalPayload {
        v: 1,
        body: input.body,
        conversation_key: input.conversation_key.map(ConversationKey::as_str),
        details: input.details,
        kind: input.kind.as_str(),
        parents,
        principal: input.principal,
        summary: input.summary,
        supersedes: input.supersedes,
        tags: input.tags,
        task_id: input.task_id,
        thread_id: input.thread_id.as_str(),
        title: input.title,
        workspace_id: input.workspace_id.as_str(),
    };
    let bytes = serde_json::to_vec(&payload)
        .map_err(|_| ContextError::invalid("canonical digest encode failed"))?;
    Ok(sha256_hex(&bytes))
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    encode_hex(&digest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::context::identity::EntryId;

    #[test]
    fn canonical_digest_sorts_parents_and_separates_principals() {
        let ws = WorkspaceId::parse("ws_01").ok();
        let thr = ThreadId::parse("thr_01").ok();
        let e1 = EntryId::parse("e1").ok();
        let e2 = EntryId::parse("e2").ok();
        let (Some(ws), Some(thr), Some(e1), Some(e2)) = (ws, thr, e1, e2) else {
            return;
        };
        let p_ab = vec![
            EntryRef {
                id: e1.clone(),
                version: 1,
            },
            EntryRef {
                id: e2.clone(),
                version: 1,
            },
        ];
        let p_ba = vec![
            EntryRef { id: e2, version: 1 },
            EntryRef { id: e1, version: 1 },
        ];
        let d1 = compute_canonical_digest(&CanonicalDigestInput {
            workspace_id: &ws,
            thread_id: &thr,
            principal: "codex-01",
            conversation_key: None,
            task_id: None,
            kind: EntryKind::Analysis,
            parents: &p_ab,
            supersedes: None,
            body: "same body",
            title: None,
            summary: None,
            tags: &[],
            details: None,
        });
        let d2 = compute_canonical_digest(&CanonicalDigestInput {
            workspace_id: &ws,
            thread_id: &thr,
            principal: "codex-01",
            conversation_key: None,
            task_id: None,
            kind: EntryKind::Analysis,
            parents: &p_ba,
            supersedes: None,
            body: "same body",
            title: None,
            summary: None,
            tags: &[],
            details: None,
        });
        let d3 = compute_canonical_digest(&CanonicalDigestInput {
            workspace_id: &ws,
            thread_id: &thr,
            principal: "agy-01",
            conversation_key: None,
            task_id: None,
            kind: EntryKind::Analysis,
            parents: &p_ab,
            supersedes: None,
            body: "same body",
            title: None,
            summary: None,
            tags: &[],
            details: None,
        });
        assert_eq!(d1.as_ref().ok(), d2.as_ref().ok());
        assert_ne!(d1.as_ref().ok(), d3.as_ref().ok());
    }
}
