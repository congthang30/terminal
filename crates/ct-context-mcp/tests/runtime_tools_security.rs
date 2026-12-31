#![cfg(feature = "mcp")]
#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_context_mcp::tools::AdapterSession;
use ct_core::context::{
    AgentId, AgentInstanceId, BootstrapGrantPayload, ConnectionId, ConnectionVerificationLevel,
    ContextStore, CreateGrantInput, GrantScope, PaneGeneration, ProviderId, StoreConfig,
    WorkspaceId,
};
use ct_core::shared_runtime::{AgentPermissionScope, AgentRuntimeStatus, RegisterAgentInstance};
use serde_json::json;
use tempfile::tempdir;

#[test]
fn m7_runtime_mcp_tools_bind_strictly_to_authenticated_grant_and_block_impersonation() {
    let dir = tempdir().expect("tmp");
    let db = dir.path().join("context.sqlite");
    let ws = WorkspaceId::generate().expect("ws");

    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("store");
    store.set_workspace_enabled(true).expect("enable");
    let thr = store.create_thread("Main").expect("thread");

    let victim_inst = AgentInstanceId::generate().expect("victim");
    let caller_inst = AgentInstanceId::generate().expect("caller");
    for (iid, name) in [(&victim_inst, "Agy 01"), (&caller_inst, "Codex 01")] {
        store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("aid"),
                instance_id: iid.clone(),
                provider_id: ProviderId::parse("codex").expect("prov"),
                display_name: name.into(),
                terminal_id: "t".into(),
                capabilities: Vec::new(),
                permission_scope: AgentPermissionScope::FullConversationShared,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms: 100,
            })
            .expect("reg");
    }

    let conn_id = ConnectionId::generate().expect("conn");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: thr.id.clone(),
            principal: "codex:pane-1".into(),
            instance_id: caller_inst.clone(),
            connection_id: conn_id.clone(),
            conversation_key: None,
            scope: GrantScope {
                can_read_list: true,
                can_read_metadata: true,
                can_read_body: true,
                allowed_write_kinds: Vec::new(),
                can_supersede_any: false,
                single_doc_ref: None,
                single_doc_consumed: false,
                verification_level: ConnectionVerificationLevel::PaneVerified,
            },
            ttl_ms: 3_600_000,
        })
        .expect("grant");

    let payload = BootstrapGrantPayload {
        workspace_id: ws.clone(),
        db_path: db.clone(),
        thread_id: thr.id,
        grant_id: grant.id.clone(),
        principal: "codex:pane-1".into(),
        author_label: "Agy 01".into(), // Deliberately matches victim display_name!
        provider: ProviderId::parse("codex").ok(),
        connection_id: conn_id,
        conversation_key: None,
        pane_generation: PaneGeneration(1),
    };
    let mut session = AdapterSession::from_bound(payload).expect("session");

    // 1. Impersonating victim_inst in args MUST fail closed
    let impersonate = session.call_tool(
        "conversation_get_latest",
        json!({ "instance_id": victim_inst.as_str() }),
    );
    assert_eq!(impersonate["isError"], true);
    assert!(
        impersonate["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("DENIED")
    );

    // 2. Omitting instance_id uses caller_inst (NOT display_name match or agents.first())
    let self_call = session.call_tool("conversation_get_latest", json!({}));
    assert_eq!(self_call["isError"], false);

    // 3. Revoking the grant MUST fail closed on workspace_get_state, agent_list, and conversation tools
    assert!(store.revoke_grant(&grant.id).expect("revoke"));
    let after_revoke_ws = session.call_tool("workspace_get_state", json!({}));
    assert_eq!(after_revoke_ws["isError"], true);
    let after_revoke_agents = session.call_tool("agent_list", json!({}));
    assert_eq!(after_revoke_agents["isError"], true);
    let after_revoke_conv = session.call_tool("conversation_get_latest", json!({}));
    assert_eq!(after_revoke_conv["isError"], true);
}
