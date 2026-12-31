use std::collections::BTreeSet;

use ct_context_spike::fixtures::{THREAD_HAND, WS_W, build_mn_mocap_store};
use ct_context_spike::mcp_server::{McpServerConfig, McpSpikeServer};
use ct_context_spike::pairing::ManualPairingSession;
use ct_context_spike::store::{ReadRequest, SearchQuery};
use ct_context_spike::types::{ConnectionGrant, ContextRef, ErrorCode, ProofLevel};
use serde_json::json;

#[test]
fn group_e_manual_pairing_fingerprint_and_unverified_single_doc_grant() {
    let mut store = build_mn_mocap_store();
    let window = ManualPairingSession::open(store.now_ms(), 60_000).expect("open pairing");
    let expected_fp = window.public_fingerprint.clone();

    let mut server = McpSpikeServer::new(
        build_mn_mocap_store(),
        McpServerConfig {
            connection_id: None,
            pairing_window: Some(window),
            ..McpServerConfig::default()
        },
    );
    let _ = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}})
                .to_string(),
        )
        .expect("init");

    let listed = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}).to_string(),
        )
        .expect("list");
    let names: Vec<&str> = listed["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    assert!(names.contains(&"context_pair_info"));

    let pair = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"context_pair_info","arguments":{}}})
                .to_string(),
        )
        .expect("pair info");
    let sc = &pair["result"]["structuredContent"];
    assert_eq!(sc["fingerprint"].as_str(), Some(expected_fp.as_str()));
    assert!(sc.get("workspace_id").is_none());
    assert!(sc.get("thread_id").is_none());
    assert!(sc.get("token").is_none());

    // Pair window expiry + close deny context_pair_info.
    let now = server.backend.store.now_ms();
    if let Some(w) = server.backend.pairing_window.as_mut() {
        assert!(w.verify_user_confirm(&expected_fp, now));
        assert!(!w.verify_user_confirm(&expected_fp, now + 60_001));
        assert!(!w.verify_user_confirm("00000000-00000000-00000000-00000000", now));
        w.close();
    }
    let closed = server
        .handle_raw_line(
            &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"context_pair_info","arguments":{}}})
                .to_string(),
        )
        .expect("closed pair");
    assert_eq!(closed["result"]["isError"], true);

    // Unverified single-doc grant: allows 1 approved ref for 1 read, denies listing or re-reading.
    let single_ref = ContextRef {
        id: "req_hand_01".into(),
        version: 1,
    };
    store.insert_grant(ConnectionGrant {
        binding_id: "bind_unverified".into(),
        workspace_id: WS_W.into(),
        thread_id: THREAD_HAND.into(),
        principal: "unverified_cli".into(),
        author_label: "User-approved unverified".into(),
        provider: None,
        instance_id: "inst_u1".into(),
        pane_generation: 1,
        connection_id: "conn_unverified".into(),
        conversation_key: None,
        proof_level: ProofLevel::SingleDocUnverified,
        binding_epoch: 1,
        policy_epoch: 1,
        can_read_list: true,
        can_read_metadata: true,
        can_read_body: true,
        can_supersede_any: false,
        writable_kinds: BTreeSet::new(),
        single_doc_ref: Some(single_ref.clone()),
        single_doc_consumed: false,
        expires_ms: store.now_ms() + 60_000,
        revoked: false,
    });

    let listed_u = store
        .search(
            "conn_unverified",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: None,
                cursor: None,
            },
        )
        .expect("restricted search returns only approved ref");
    assert_eq!(listed_u.items.len(), 1);
    assert_eq!(listed_u.items[0].reference, single_ref);

    assert!(
        store
            .read(
                "conn_unverified",
                &ReadRequest {
                    reference: single_ref.clone(),
                    bytes: None,
                    cursor: None,
                }
            )
            .is_ok()
    );
    let second = store
        .read(
            "conn_unverified",
            &ReadRequest {
                reference: single_ref,
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("one-shot grant must be consumed");
    assert_eq!(second.code, ErrorCode::Denied);
}
