use std::sync::Mutex;
use std::sync::mpsc::{self, Receiver, SyncSender, TrySendError};

use serde::{Deserialize, Serialize};

use crate::context::{AgentInstanceId, ContextError, ContextStore, WorkspaceId};
use crate::shared_runtime::events::{EventVisibility, RuntimeEventRecord};
use crate::shared_runtime::identity::AgentPermissionScope;

pub const DEFAULT_EVENT_BUS_CAPACITY: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeSyncNotice {
    pub workspace_id: WorkspaceId,
    pub event_sequence: i64,
    pub workspace_revision: i64,
    pub event_type: String,
    pub visibility: EventVisibility,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceDelta {
    pub workspace_id: WorkspaceId,
    pub from_sequence: i64,
    pub to_sequence: i64,
    pub workspace_revision: i64,
    pub events: Vec<RuntimeEventRecord>,
    pub has_more: bool,
    pub is_context_stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextFreshnessState {
    Fresh,
    Behind { revisions_behind: i64 },
    Stale { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextFreshnessStatus {
    pub instance_id: AgentInstanceId,
    pub workspace_revision: i64,
    pub latest_event_sequence: i64,
    pub last_delivered_revision: i64,
    pub last_acknowledged_revision: i64,
    pub state: ContextFreshnessState,
}

pub struct RuntimeEventBus {
    capacity: usize,
    subscribers: Mutex<Vec<SubscriberSlot>>,
}

struct SubscriberSlot {
    id: String,
    sender: SyncSender<RuntimeSyncNotice>,
}

impl RuntimeEventBus {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.clamp(16, 4096),
            subscribers: Mutex::new(Vec::new()),
        }
    }

    pub fn subscribe(&self, subscriber_id: impl Into<String>) -> Receiver<RuntimeSyncNotice> {
        let (tx, rx) = mpsc::sync_channel(self.capacity);
        if let Ok(mut subs) = self.subscribers.lock() {
            subs.push(SubscriberSlot {
                id: subscriber_id.into(),
                sender: tx,
            });
        }
        rx
    }

    pub fn unsubscribe(&self, subscriber_id: &str) {
        if let Ok(mut subs) = self.subscribers.lock() {
            subs.retain(|s| s.id != subscriber_id);
        }
    }

    // Non-blocking fan-out: slow subscribers drop live notices and recover via SQLite delta replay.
    pub fn publish(&self, notice: RuntimeSyncNotice) -> (usize, usize) {
        let Ok(mut subs) = self.subscribers.lock() else {
            return (0, 0);
        };
        let mut delivered = 0usize;
        let mut lagged = 0usize;
        subs.retain(|slot| match slot.sender.try_send(notice.clone()) {
            Ok(()) => {
                delivered += 1;
                true
            }
            Err(TrySendError::Full(_)) => {
                lagged += 1;
                true
            }
            Err(TrySendError::Disconnected(_)) => false,
        });
        (delivered, lagged)
    }

    pub fn subscriber_count(&self) -> usize {
        self.subscribers.lock().map_or(0, |s| s.len())
    }
}

impl Default for RuntimeEventBus {
    fn default() -> Self {
        Self::new(DEFAULT_EVENT_BUS_CAPACITY)
    }
}

impl ContextStore {
    pub fn get_workspace_delta(
        &self,
        requesting_instance_id: &AgentInstanceId,
        after_sequence: i64,
        limit: usize,
    ) -> Result<WorkspaceDelta, ContextError> {
        let agent = self.get_agent_instance(requesting_instance_id)?;
        let ws = self.workspace_state()?;
        let allowed = allowed_visibilities_for(agent.permission_scope);
        let fetch_limit = limit.clamp(1, 200).saturating_add(1).min(500);
        let mut events =
            self.read_runtime_events_since(after_sequence, fetch_limit, Some(&allowed))?;
        let has_more = events.len() > limit.clamp(1, 200);
        if has_more {
            events.truncate(limit.clamp(1, 200));
        }
        let to_sequence = events.last().map_or(after_sequence, |e| e.sequence);
        let is_context_stale =
            ws.current_revision > agent.last_delivered_revision || to_sequence > after_sequence;
        Ok(WorkspaceDelta {
            workspace_id: ws.id,
            from_sequence: after_sequence,
            to_sequence,
            workspace_revision: ws.current_revision,
            events,
            has_more,
            is_context_stale,
        })
    }

    pub fn check_context_freshness(
        &self,
        instance_id: &AgentInstanceId,
    ) -> Result<ContextFreshnessStatus, ContextError> {
        let agent = self.get_agent_instance(instance_id)?;
        let ws = self.workspace_state()?;
        let latest_seq = self.latest_runtime_event_sequence()?;
        let state = if agent.last_delivered_revision == 0 && ws.current_revision > 0 {
            ContextFreshnessState::Stale {
                reason: "no context has been delivered to this agent yet".into(),
            }
        } else if ws.current_revision > agent.last_delivered_revision {
            ContextFreshnessState::Behind {
                revisions_behind: ws.current_revision - agent.last_delivered_revision,
            }
        } else {
            ContextFreshnessState::Fresh
        };
        Ok(ContextFreshnessStatus {
            instance_id: agent.instance_id,
            workspace_revision: ws.current_revision,
            latest_event_sequence: latest_seq,
            last_delivered_revision: agent.last_delivered_revision,
            last_acknowledged_revision: agent.last_acknowledged_revision,
            state,
        })
    }
}

fn allowed_visibilities_for(scope: AgentPermissionScope) -> Vec<EventVisibility> {
    match scope {
        AgentPermissionScope::Private => Vec::new(),
        AgentPermissionScope::TaskShared => vec![EventVisibility::TaskShared],
        AgentPermissionScope::ThreadShared => {
            vec![EventVisibility::TaskShared, EventVisibility::ThreadShared]
        }
        AgentPermissionScope::WorkspaceShared => vec![
            EventVisibility::TaskShared,
            EventVisibility::ThreadShared,
            EventVisibility::WorkspaceShared,
        ],
        AgentPermissionScope::FullConversationShared => vec![
            EventVisibility::TaskShared,
            EventVisibility::ThreadShared,
            EventVisibility::WorkspaceShared,
            EventVisibility::FullConversationShared,
        ],
    }
}
