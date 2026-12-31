use serde::{Deserialize, Serialize};

use crate::context::{AgentInstanceId, ContextError, ThreadId, WorkspaceId};
use crate::shared_runtime::conversations::ConversationSharingScope;

pub const MAX_GRAPH_DEPTH: usize = 8;
pub const MAX_GRAPH_NODES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextNodeKind {
    Workspace,
    Agent,
    Session,
    Conversation,
    Message,
    Thread,
    Requirement,
    Decision,
    Analysis,
    Task,
    Implementation,
    File,
    GitCommit,
    Review,
    Issue,
    Fix,
    Test,
    Artifact,
    Summary,
}

impl ContextNodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Workspace => "workspace",
            Self::Agent => "agent",
            Self::Session => "session",
            Self::Conversation => "conversation",
            Self::Message => "message",
            Self::Thread => "thread",
            Self::Requirement => "requirement",
            Self::Decision => "decision",
            Self::Analysis => "analysis",
            Self::Task => "task",
            Self::Implementation => "implementation",
            Self::File => "file",
            Self::GitCommit => "git_commit",
            Self::Review => "review",
            Self::Issue => "issue",
            Self::Fix => "fix",
            Self::Test => "test",
            Self::Artifact => "artifact",
            Self::Summary => "summary",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, ContextError> {
        serde_json::from_str(&format!("\"{raw}\""))
            .map_err(|_| ContextError::incompatible("stored context node kind invalid"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ContextRelationKind {
    BelongsTo,
    CreatedBy,
    RepliesTo,
    References,
    DependsOn,
    Implements,
    Modifies,
    Reviews,
    Identifies,
    Fixes,
    Verifies,
    Supersedes,
    Invalidates,
    ConflictsWith,
    DerivedFrom,
    AssignedTo,
    Continues,
    HandoffTo,
}

impl ContextRelationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BelongsTo => "belongs_to",
            Self::CreatedBy => "created_by",
            Self::RepliesTo => "replies_to",
            Self::References => "references",
            Self::DependsOn => "depends_on",
            Self::Implements => "implements",
            Self::Modifies => "modifies",
            Self::Reviews => "reviews",
            Self::Identifies => "identifies",
            Self::Fixes => "fixes",
            Self::Verifies => "verifies",
            Self::Supersedes => "supersedes",
            Self::Invalidates => "invalidates",
            Self::ConflictsWith => "conflicts_with",
            Self::DerivedFrom => "derived_from",
            Self::AssignedTo => "assigned_to",
            Self::Continues => "continues",
            Self::HandoffTo => "handoff_to",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, ContextError> {
        serde_json::from_str(&format!("\"{raw}\""))
            .map_err(|_| ContextError::incompatible("stored context relation kind invalid"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TraversalDirection {
    Outgoing,
    Incoming,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterNodeInput {
    pub node_kind: ContextNodeKind,
    pub ref_id: String,
    pub title: String,
    pub visibility: ConversationSharingScope,
    pub thread_id: Option<ThreadId>,
    pub owner_instance_id: Option<AgentInstanceId>,
    pub created_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextNodeRecord {
    pub node_id: String,
    pub workspace_id: WorkspaceId,
    pub node_kind: ContextNodeKind,
    pub ref_id: String,
    pub title: String,
    pub visibility: ConversationSharingScope,
    pub thread_id: Option<ThreadId>,
    pub owner_instance_id: Option<AgentInstanceId>,
    pub created_ms: i64,
    pub invalidated_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterEdgeInput {
    pub from_node_id: String,
    pub to_node_id: String,
    pub relation_kind: ContextRelationKind,
    pub evidence_ref: Option<String>,
    pub created_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextEdgeRecord {
    pub edge_id: String,
    pub workspace_id: WorkspaceId,
    pub from_node_id: String,
    pub to_node_id: String,
    pub relation_kind: ContextRelationKind,
    pub evidence_ref: Option<String>,
    pub created_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphTraversalQuery {
    pub start_node_id: String,
    pub requesting_instance_id: AgentInstanceId,
    pub direction: TraversalDirection,
    pub relations: Option<Vec<ContextRelationKind>>,
    pub max_depth: usize,
    pub max_nodes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphTraversalNode {
    pub node: ContextNodeRecord,
    pub depth: usize,
    pub via_relation: Option<ContextRelationKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphTraversalResult {
    pub nodes: Vec<GraphTraversalNode>,
    pub edges: Vec<ContextEdgeRecord>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaleDependencyFinding {
    pub node_id: String,
    pub node_kind: ContextNodeKind,
    pub ref_id: String,
    pub reason: String,
    pub superseded_by: Option<String>,
}
