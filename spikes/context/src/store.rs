use std::collections::{BTreeMap, BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

use crate::types::{
    ConnectionGrant, ContextKind, ContextRef, ContractError, EntryDetails, EntryMeta, EntrySource,
    ErrorCode, Freshness, Lifecycle, Resolution, VerificationStatus,
};

pub const DEFAULT_QUOTA_BYTES: usize = 512 * 1024;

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
}

pub struct OracleStore {
    pub workspaces: HashMap<String, WorkspaceState>,
    pub grants: HashMap<String, ConnectionGrant>,
    pub entries: Vec<StoredEntry>,
    pub receipts: Vec<StoredReceipt>,
    pub cursors: HashMap<String, CursorToken>,
    pub now_ms: u64,
    pub next_id: u64,
    pub mutation_count: u64,
}

impl Default for OracleStore {
    fn default() -> Self {
        Self::new(1_798_761_600_000)
    }
}

impl OracleStore {
    pub fn new(now_ms: u64) -> Self {
        Self {
            workspaces: HashMap::new(),
            grants: HashMap::new(),
            entries: Vec::new(),
            receipts: Vec::new(),
            cursors: HashMap::new(),
            now_ms,
            next_id: 100,
            mutation_count: 0,
        }
    }

    pub fn add_workspace(&mut self, id: &str, store_epoch: &str) {
        self.workspaces.insert(
            id.to_string(),
            WorkspaceState {
                id: id.to_string(),
                store_epoch: store_epoch.to_string(),
                policy_epoch: 1,
                enabled: true,
                current_revision: 0,
                threads: BTreeMap::new(),
                quota_bytes: DEFAULT_QUOTA_BYTES,
                used_bytes: 0,
            },
        );
    }

    pub fn add_thread(&mut self, workspace_id: &str, thread_id: &str, title: &str) {
        if let Some(ws) = self.workspaces.get_mut(workspace_id) {
            ws.threads.insert(
                thread_id.to_string(),
                ThreadState {
                    id: thread_id.to_string(),
                    title: title.to_string(),
                    archived: false,
                    last_changed_revision: ws.current_revision,
                },
            );
        }
    }

    pub fn insert_grant(&mut self, grant: ConnectionGrant) {
        self.grants.insert(grant.connection_id.clone(), grant);
    }

    pub fn revoke_connection(&mut self, connection_id: &str) {
        if let Some(grant) = self.grants.get_mut(connection_id) {
            grant.revoked = true;
            grant.binding_epoch += 1;
        }
    }

    pub fn switch_grant_thread(&mut self, connection_id: &str, new_thread_id: &str) {
        if let Some(grant) = self.grants.get_mut(connection_id) {
            grant.thread_id = new_thread_id.to_string();
            grant.binding_epoch += 1;
        }
    }

    pub fn bump_policy_epoch(&mut self, workspace_id: &str) {
        if let Some(ws) = self.workspaces.get_mut(workspace_id) {
            ws.policy_epoch += 1;
        }
    }

    pub fn disable_workspace(&mut self, workspace_id: &str) {
        if let Some(ws) = self.workspaces.get_mut(workspace_id) {
            ws.enabled = false;
            ws.policy_epoch += 1;
        }
    }

    pub fn active_grant(&self, connection_id: &str) -> Result<ConnectionGrant, ContractError> {
        let grant = self
            .grants
            .get(connection_id)
            .ok_or_else(|| ContractError::fatal(ErrorCode::Unbound))?;
        let ws = self
            .workspaces
            .get(&grant.workspace_id)
            .ok_or_else(|| ContractError::fatal(ErrorCode::Denied))?;
        if !ws.enabled || !grant.is_active(self.now_ms, ws.policy_epoch) {
            return Err(ContractError::fatal(ErrorCode::Denied));
        }
        Ok(grant.clone())
    }

    pub fn allocate_revision(&mut self, workspace_id: &str) -> Result<u64, ContractError> {
        let ws = self
            .workspaces
            .get_mut(workspace_id)
            .ok_or_else(|| ContractError::fatal(ErrorCode::Denied))?;
        ws.current_revision += 1;
        self.mutation_count += 1;
        Ok(ws.current_revision)
    }

    pub fn next_entity_id(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}_{}", self.next_id)
    }
}
