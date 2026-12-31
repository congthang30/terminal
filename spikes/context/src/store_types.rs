use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::types::{
    ContextKind, ContextRef, EntryDetails, EntryMeta, EntrySource, Freshness, Lifecycle,
    Resolution, VerificationStatus,
};

#[derive(Debug, Clone)]
pub struct StoredEntry {
    pub workspace_id: String,
    pub thread_id: String,
    pub series: String,
    pub reference: ContextRef,
    pub kind: ContextKind,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub tags: Vec<String>,
    pub task_id: Option<String>,
    pub owner_principal: Option<String>,
    pub author: String,
    pub provider: Option<String>,
    pub source: EntrySource,
    pub created_revision: u64,
    pub changed_revision: u64,
    pub deleted_revision: Option<u64>,
    pub created_ms: u64,
    pub lifecycle: Lifecycle,
    pub freshness: Freshness,
    pub verification_status: VerificationStatus,
    pub parent_refs: Vec<ContextRef>,
    pub supersedes: Option<ContextRef>,
    pub body: Option<String>,
    pub details: Option<EntryDetails>,
    pub allowed_principals: Option<BTreeSet<String>>,
}

#[derive(Debug, Clone)]
pub struct StoredReceipt {
    pub workspace_id: String,
    pub thread_id: String,
    pub principal: String,
    pub namespace: String,
    pub operation_key: String,
    pub digest: String,
    pub reference: ContextRef,
    pub committed_revision: u64,
    pub created_ms: u64,
}

#[derive(Debug, Clone)]
pub struct WorkspaceState {
    pub id: String,
    pub store_epoch: String,
    pub policy_epoch: u64,
    pub enabled: bool,
    pub current_revision: u64,
    pub threads: BTreeMap<String, ThreadState>,
    pub quota_bytes: usize,
    pub used_bytes: usize,
}

#[derive(Debug, Clone)]
pub struct ThreadState {
    pub id: String,
    pub title: String,
    pub archived: bool,
    pub last_changed_revision: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub kind: Option<ContextKind>,
    pub provider: Option<String>,
    pub query: Option<String>,
    pub related_to: Option<ContextRef>,
    pub task_id: Option<String>,
    pub limit: Option<usize>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchOutput {
    pub resolution: Resolution,
    pub items: Vec<EntryMeta>,
    pub watermark: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadRequest {
    #[serde(rename = "ref")]
    pub reference: ContextRef,
    pub bytes: Option<usize>,
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadOutput {
    pub meta: EntryMeta,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<EntryDetails>,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishRequest {
    pub kind: ContextKind,
    pub body: String,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub tags: Option<Vec<String>>,
    pub task_id: Option<String>,
    pub parents: Option<Vec<ContextRef>>,
    pub supersedes: Option<ContextRef>,
    pub details: Option<EntryDetails>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishOutput {
    #[serde(rename = "ref")]
    pub reference: ContextRef,
    pub committed_revision: u64,
    pub replayed: bool,
}

#[derive(Debug, Clone)]
pub struct CursorToken {
    pub workspace_id: String,
    pub store_epoch: String,
    pub policy_epoch: u64,
    pub binding_epoch: u64,
    pub principal: String,
    pub thread_id: String,
    pub watermark: u64,
    pub offset: usize,
    pub filter_digest: String,
    pub reference: Option<ContextRef>,
    pub expires_ms: u64,
}
