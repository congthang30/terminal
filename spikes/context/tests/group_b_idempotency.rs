use ct_context_spike::fixtures::build_mn_mocap_store;
use ct_context_spike::mcp_server::{McpServerConfig, McpSpikeServer};
use ct_context_spike::schema::{DescriptionVariant, SchemaMode};
use serde_json::json;

#[test]
fn group_b_lost_ack_replay_conflict_possible_duplicate_and_supersede_cas() {
    let mut server = McpSpikeServer::new(
        build_mn_mocap_store(),
        McpServerConfig {
            connection_id: Some("conn_codex_01".into()),
            variant: DescriptionVariant::B,
            schema_mode: SchemaMode::DefsRef,
            pairing_window: None,
            drop_next_publish_ack: true,
            override_op_namespace: Some("codex_hook".into()),
            override_op_key: Some("stable_evt_42".into()),
        },
    );
    let base_mutations = server.backend.store.mutation_count;
    let init = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})
                .to_string(),
        )
        .expect("init");
    assert_eq!(init["result"]["protocolVersion"], "2025-11-25");

    let req = json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": "context_publish", "arguments": { "kind": "analysis", "body": "Lost ACK body" } }
    });
    assert!(server.handle_raw_line(&req.to_string()).is_none());
    assert_eq!(server.backend.store.mutation_count, base_mutations + 1);

    let replay = server.handle_raw_line(&req.to_string()).expect("replay");
    assert_eq!(replay["result"]["structuredContent"]["replayed"], true);
    assert_eq!(server.backend.store.mutation_count, base_mutations + 1);
    let first_ref = replay["result"]["structuredContent"]["ref"].clone();

    let conflict = server
        .handle_raw_line(
            &json!({
                "jsonrpc": "2.0", "id": 2, "method": "tools/call",
                "params": { "name": "context_publish", "arguments": { "kind": "analysis", "body": "Mutated body" } }
            })
            .to_string(),
        )
        .expect("conflict");
    assert!(
        conflict["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("CONFLICT")
    );

    server.config.override_op_key = Some("different_key_99".into());
    let dup = server.handle_raw_line(&req.to_string()).expect("dup");
    assert!(
        dup["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("POSSIBLE_DUPLICATE")
    );

    server.config.override_op_key = Some("sup_key_1".into());
    let sup1 = server
        .handle_raw_line(
            &json!({
                "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                "params": { "name": "context_publish", "arguments": { "kind": "analysis", "body": "Updated v2", "supersedes": first_ref } }
            })
            .to_string(),
        )
        .expect("sup1");
    assert_eq!(sup1["result"]["structuredContent"]["ref"]["version"], 2);

    server.config.override_op_key = Some("sup_key_2".into());
    let sup2 = server
        .handle_raw_line(
            &json!({
                "jsonrpc": "2.0", "id": 4, "method": "tools/call",
                "params": { "name": "context_publish", "arguments": { "kind": "analysis", "body": "Competing v2", "supersedes": first_ref } }
            })
            .to_string(),
        )
        .expect("sup2");
    assert!(
        sup2["result"]["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .contains("STALE_VERSION")
    );
}
