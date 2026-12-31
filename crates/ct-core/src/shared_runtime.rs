pub mod conversations;
mod event_replay;
mod event_store;
pub mod events;
pub mod graph;
pub mod identity;
pub mod registry;
mod registry_ops;
mod session_ops;
mod session_store;
pub mod sessions;

pub use crate::context::{RuntimeConfig, RuntimeHealthReport, SharedStateRuntime};
pub use conversations::{
    AuthorizedConversationSummary, CaptureConfidence, CaptureMessageInput, CaptureMethod,
    CapturedConversationMessage, CapturedMessageRecord, ConversationListFilter,
    ConversationMessagePage, ConversationRecord, ConversationRole, ConversationSearchHit,
    ConversationSearchQuery, ConversationSharingScope, CreateConversationInput, LastMessagesQuery,
    LatestMessageQuery, MessageCompletionState, ReadConversationInput,
    RetrievedConversationMessage,
};
pub use event_replay::{FailedRuntimeEventRecord, MAX_EVENT_REPLAY_BATCH, RuntimeCheckpoint};
pub use events::{AppendRuntimeEvent, EventVisibility, RuntimeEventRecord};
pub use graph::{
    ContextEdgeRecord, ContextNodeKind, ContextNodeRecord, ContextRelationKind, GraphTraversalNode,
    GraphTraversalQuery, GraphTraversalResult, MAX_GRAPH_DEPTH, MAX_GRAPH_NODES, RegisterEdgeInput,
    RegisterNodeInput, StaleDependencyFinding, TraversalDirection,
};
pub use identity::{
    AgentCapability, AgentInstanceRecord, AgentPermissionScope, AgentRuntimeStatus,
    RegisterAgentInstance,
};
pub use session_ops::{ForkSessionInput, SessionVerificationEvidence};
pub use sessions::{
    NativeIdentityStatus, ResumeSessionInput, RuntimeSessionRecord, StartSessionInput,
};
