use crate::context::claim::FileClaim;
use crate::context::entry::{EntryMeta, ThreadRecord};
use crate::context::error::ContextError;
use crate::context::handoff::AgentTask;
use crate::context::identity::{StoreEpoch, ThreadId};
use crate::context::policy::{Actor, GrantBinding};
use crate::context::store::ContextStore;
use crate::context::store_auto_publish::AutoPublishProviderPolicy;
use crate::context::store_search::SearchInput;
use crate::context::store_search_rank::ReadSnapshotGuard;

#[derive(Debug, Clone)]
pub struct WorkspaceSnapshotRequest {
    pub include_archived: bool,
    pub preferred_thread: Option<ThreadId>,
    pub search_input: SearchInput,
}

#[derive(Debug, Clone)]
pub struct WorkspaceSnapshot {
    pub store_epoch: StoreEpoch,
    pub current_revision: i64,
    pub threads: Vec<ThreadRecord>,
    pub selected_thread: Option<ThreadId>,
    pub entries: Vec<EntryMeta>,
    pub next_cursor: Option<String>,
    pub grants: Vec<GrantBinding>,
    pub tasks: Vec<AgentTask>,
    pub claims: Vec<FileClaim>,
    pub auto_publish_policies: Vec<AutoPublishProviderPolicy>,
}

impl ContextStore {
    /// Captures a mutually consistent workspace snapshot (threads, entries, grants, tasks,
    /// claims, policies, store_epoch, and current_revision) inside ONE SQLite DEFERRED
    /// read transaction so concurrent external MCP commits cannot cause revision/entry skew.
    pub fn read_workspace_snapshot(
        &self,
        actor: &Actor,
        req: WorkspaceSnapshotRequest,
    ) -> Result<WorkspaceSnapshot, ContextError> {
        let _snap = ReadSnapshotGuard::enter(&self.conn)?;
        let ws = self.workspace_state()?;
        let threads = self.list_threads(req.include_archived)?;
        let selected_thread = req
            .preferred_thread
            .filter(|tid| threads.iter().any(|t| &t.id == tid))
            .or_else(|| threads.first().map(|t| t.id.clone()));
        let (entries, next_cursor) = if let Some(ref tid) = selected_thread {
            let out = self.search(actor, tid, req.search_input)?;
            (out.items, out.next)
        } else {
            (Vec::new(), None)
        };
        let grants = self.list_active_grants()?;
        let tasks = selected_thread
            .as_ref()
            .map(|tid| self.list_tasks(tid))
            .transpose()?
            .unwrap_or_default();
        let claims = selected_thread
            .as_ref()
            .map(|tid| self.list_thread_active_claims(tid))
            .transpose()?
            .unwrap_or_default();
        let auto_publish_policies = self.list_auto_publish_policies()?;
        Ok(WorkspaceSnapshot {
            store_epoch: ws.store_epoch,
            current_revision: ws.current_revision,
            threads,
            selected_thread,
            entries,
            next_cursor,
            grants,
            tasks,
            claims,
            auto_publish_policies,
        })
    }
}
