use std::collections::BTreeSet;

use crate::fixtures::{THREAD_DOCS, THREAD_HAND, WS_W};
use crate::store::OracleStore;
use crate::types::{ConnectionGrant, ContextKind, ProofLevel};

pub fn all_writable_kinds() -> BTreeSet<ContextKind> {
    [
        ContextKind::Requirement,
        ContextKind::Analysis,
        ContextKind::Implementation,
        ContextKind::Review,
        ContextKind::Fix,
        ContextKind::Test,
        ContextKind::Decision,
    ]
    .into_iter()
    .collect()
}

pub fn seed_default_grants(store: &mut OracleStore) {
    let kinds = all_writable_kinds();
    let now = store.now_ms();
    let specs = [
        (
            "conn_codex_01",
            "principal_codex_01",
            "Codex 01",
            "codex",
            "inst_c1",
            "conv_c1",
            THREAD_HAND,
        ),
        (
            "conn_codex_02",
            "principal_codex_02",
            "Codex 02",
            "codex",
            "inst_c2",
            "conv_c2",
            THREAD_HAND,
        ),
        (
            "conn_agy_01",
            "principal_agy_01",
            "Agy 01",
            "agy",
            "inst_a1",
            "conv_a1",
            THREAD_HAND,
        ),
        (
            "conn_agy_02",
            "principal_agy_02",
            "Agy 02",
            "agy",
            "inst_a2",
            "conv_a2",
            THREAD_HAND,
        ),
        (
            "conn_claude_01",
            "principal_claude_01",
            "Claude 01",
            "claude",
            "inst_cl1",
            "conv_cl1",
            THREAD_HAND,
        ),
        (
            "conn_claude_02",
            "principal_claude_02",
            "Claude 02",
            "claude",
            "inst_cl2",
            "conv_cl2",
            THREAD_HAND,
        ),
        (
            "conn_gemini_01",
            "principal_gemini_01",
            "Gemini 01",
            "gemini",
            "inst_g1",
            "conv_g1",
            THREAD_DOCS,
        ),
    ];
    for (conn, principal, author, provider, inst, conv, thread) in specs {
        store.insert_grant(ConnectionGrant {
            binding_id: format!("bind_{conn}"),
            workspace_id: WS_W.into(),
            thread_id: thread.into(),
            principal: principal.into(),
            author_label: author.into(),
            provider: Some(provider.into()),
            instance_id: inst.into(),
            pane_generation: 1,
            connection_id: conn.into(),
            conversation_key: Some(conv.into()),
            proof_level: ProofLevel::ExactConversation,
            binding_epoch: 1,
            policy_epoch: 1,
            can_read_list: true,
            can_read_metadata: true,
            can_read_body: true,
            can_supersede_any: false,
            writable_kinds: kinds.clone(),
            single_doc_ref: None,
            single_doc_consumed: false,
            expires_ms: now.saturating_add(28_800_000),
            revoked: false,
        });
    }
}
