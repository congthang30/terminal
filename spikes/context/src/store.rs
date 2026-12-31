use std::collections::{BTreeMap, HashMap};

pub use crate::store_types::{
    CursorToken, PublishOutput, PublishRequest, ReadOutput, ReadRequest, SearchOutput, SearchQuery,
    StoredEntry, StoredReceipt, ThreadState, WorkspaceState,
};
use crate::types::{ConnectionGrant, ContractError, ErrorCode, MAX_SAFE_INT, SpikeClock};

pub const DEFAULT_QUOTA_BYTES: usize = 512 * 1024;

pub struct OracleStore {
    pub workspaces: HashMap<String, WorkspaceState>,
    pub grants: HashMap<String, ConnectionGrant>,
    pub active_pane_generations: HashMap<String, u64>,
    pub active_conversations: HashMap<String, String>,
    pub entries: Vec<StoredEntry>,
    pub receipts: Vec<StoredReceipt>,
    pub cursors: HashMap<String, CursorToken>,
    pub clock: SpikeClock,
    pub next_id: u64,
    pub mutation_count: u64,
    pub fail_next_receipt_commit: bool,
}

impl Default for OracleStore {
    fn default() -> Self {
        Self::new(1_798_761_600_000)
    }
}

impl OracleStore {
    pub fn new(now_ms: u64) -> Self {
        Self::with_clock(SpikeClock::Fake(now_ms))
    }

    pub fn new_system() -> Self {
        Self::with_clock(SpikeClock::System)
    }

    pub fn with_clock(clock: SpikeClock) -> Self {
        Self {
            workspaces: HashMap::new(),
            grants: HashMap::new(),
            active_pane_generations: HashMap::new(),
            active_conversations: HashMap::new(),
            entries: Vec::new(),
            receipts: Vec::new(),
            cursors: HashMap::new(),
            clock,
            next_id: 100,
            mutation_count: 0,
            fail_next_receipt_commit: false,
        }
    }

    pub fn now_ms(&self) -> u64 {
        self.clock.now_ms()
    }

    pub fn advance_ms(&mut self, delta: u64) {
        self.clock.advance_ms(delta);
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
        self.active_pane_generations
            .insert(grant.instance_id.clone(), grant.pane_generation);
        if let Some(conv) = &grant.conversation_key {
            self.active_conversations
                .insert(grant.instance_id.clone(), conv.clone());
        }
        self.grants.insert(grant.connection_id.clone(), grant);
    }

    pub fn set_active_pane_generation(&mut self, instance_id: &str, generation: u64) {
        self.active_pane_generations
            .insert(instance_id.to_string(), generation);
    }

    pub fn notify_conversation_changed(&mut self, instance_id: &str, new_conversation_key: &str) {
        self.active_conversations
            .insert(instance_id.to_string(), new_conversation_key.to_string());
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
        if !ws.enabled
            || !grant.is_active(self.now_ms(), ws.policy_epoch)
            || !ws.threads.contains_key(&grant.thread_id)
        {
            return Err(ContractError::fatal(ErrorCode::Denied));
        }
        if let Some(&live_gen) = self.active_pane_generations.get(&grant.instance_id)
            && live_gen != grant.pane_generation
        {
            return Err(ContractError::fatal(ErrorCode::Denied));
        }
        if let Some(live_conv) = self.active_conversations.get(&grant.instance_id)
            && grant.conversation_key.as_deref() != Some(live_conv.as_str())
        {
            return Err(ContractError::fatal(ErrorCode::Denied));
        }
        Ok(grant.clone())
    }

    pub fn allocate_revision(&mut self, workspace_id: &str) -> Result<u64, ContractError> {
        let ws = self
            .workspaces
            .get_mut(workspace_id)
            .ok_or_else(|| ContractError::fatal(ErrorCode::Denied))?;
        if ws.current_revision >= MAX_SAFE_INT {
            return Err(ContractError::fatal(ErrorCode::Quota));
        }
        ws.current_revision += 1;
        self.mutation_count += 1;
        Ok(ws.current_revision)
    }

    pub fn touch_thread_revision(&mut self, workspace_id: &str, thread_id: &str, rev: u64) {
        if let Some(ws) = self.workspaces.get_mut(workspace_id)
            && let Some(th) = ws.threads.get_mut(thread_id)
        {
            th.last_changed_revision = rev;
        }
    }

    pub fn prune_expired_cursors(&mut self) {
        let now = self.now_ms();
        self.cursors.retain(|_, tok| now <= tok.expires_ms);
    }

    pub fn next_entity_id(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}_{}", self.next_id)
    }
}
