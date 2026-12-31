#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ProviderId, StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, ContextNodeKind, ContextRelationKind,
    ConversationSharingScope, GraphTraversalQuery, RegisterAgentInstance, RegisterEdgeInput,
    RegisterNodeInput, TraversalDirection,
};
use tempfile::tempdir;

#[test]
fn graph_traversal_prevents_cycles_enforces_permissions_and_detects_stale() {
    let dir = tempdir().expect("dir");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("open");

    let agy = AgentInstanceId::generate().expect("agy");
    let codex = AgentInstanceId::generate().expect("codex");
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("a1"),
            instance_id: agy.clone(),
            provider_id: ProviderId::parse("agy").expect("agy"),
            display_name: "Agy 01".into(),
            terminal_id: "p1".into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::WorkspaceShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: 10,
        })
        .expect("reg agy");
    store
        .register_agent_instance(RegisterAgentInstance {
            agent_id: AgentId::generate().expect("a2"),
            instance_id: codex.clone(),
            provider_id: ProviderId::parse("codex").expect("codex"),
            display_name: "Codex 01".into(),
            terminal_id: "p2".into(),
            capabilities: Vec::new(),
            permission_scope: AgentPermissionScope::WorkspaceShared,
            runtime_status: AgentRuntimeStatus::Active,
            now_ms: 11,
        })
        .expect("reg codex");

    let dec1 = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Decision,
            ref_id: "dec-sqlite-v1".into(),
            title: "Use SQLite WAL".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: None,
            owner_instance_id: Some(agy.clone()),
            created_ms: 20,
        })
        .expect("dec1");
    let impl1 = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Implementation,
            ref_id: "impl-store".into(),
            title: "Implement ContextStore".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: None,
            owner_instance_id: Some(codex.clone()),
            created_ms: 21,
        })
        .expect("impl1");
    let private_note = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Analysis,
            ref_id: "priv-note".into(),
            title: "Private Agy Scratchpad".into(),
            visibility: ConversationSharingScope::Private,
            thread_id: None,
            owner_instance_id: Some(agy.clone()),
            created_ms: 22,
        })
        .expect("priv");
    let dec2 = store
        .register_context_node(RegisterNodeInput {
            node_kind: ContextNodeKind::Decision,
            ref_id: "dec-sqlite-v2".into(),
            title: "Use SQLite WAL + FTS5".into(),
            visibility: ConversationSharingScope::WorkspaceShared,
            thread_id: None,
            owner_instance_id: Some(agy.clone()),
            created_ms: 25,
        })
        .expect("dec2");

    store
        .register_context_edge(RegisterEdgeInput {
            from_node_id: impl1.node_id.clone(),
            to_node_id: dec1.node_id.clone(),
            relation_kind: ContextRelationKind::DependsOn,
            evidence_ref: None,
            created_ms: 23,
        })
        .expect("edge dep");
    // Create a cycle back and a link to a private node
    store
        .register_context_edge(RegisterEdgeInput {
            from_node_id: dec1.node_id.clone(),
            to_node_id: impl1.node_id.clone(),
            relation_kind: ContextRelationKind::References,
            evidence_ref: None,
            created_ms: 24,
        })
        .expect("edge cycle");
    store
        .register_context_edge(RegisterEdgeInput {
            from_node_id: impl1.node_id.clone(),
            to_node_id: private_note.node_id.clone(),
            relation_kind: ContextRelationKind::References,
            evidence_ref: None,
            created_ms: 24,
        })
        .expect("edge priv");
    // Supersede dec1 -> marks dec1 invalidated
    store
        .register_context_edge(RegisterEdgeInput {
            from_node_id: dec2.node_id.clone(),
            to_node_id: dec1.node_id.clone(),
            relation_kind: ContextRelationKind::Supersedes,
            evidence_ref: None,
            created_ms: 26,
        })
        .expect("edge supersede");

    // Codex traverses from impl1 -> sees impl1 & dec1, does NOT loop, does NOT see private_note
    let res = store
        .traverse_context_graph(GraphTraversalQuery {
            start_node_id: impl1.node_id.clone(),
            requesting_instance_id: codex.clone(),
            direction: TraversalDirection::Outgoing,
            relations: None,
            max_depth: 5,
            max_nodes: 50,
        })
        .expect("traverse");
    assert_eq!(res.nodes.len(), 2);
    assert!(
        res.nodes
            .iter()
            .all(|n| n.node.node_id != private_note.node_id)
    );

    // Stale dependency detection finds dec1 superseded by dec2!
    let stale = store
        .detect_stale_dependencies(&impl1.node_id, &codex)
        .expect("stale");
    assert_eq!(stale.len(), 1);
    assert_eq!(stale[0].node_id, dec1.node_id);
    assert_eq!(
        stale[0].superseded_by.as_deref(),
        Some(dec2.node_id.as_str())
    );
}
