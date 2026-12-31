#![allow(clippy::expect_used, reason = "benchmark assertions")]

use std::sync::Arc;
use std::time::Instant;

use ct_core::context::{
    AgentId, AgentInstanceId, ContextStore, ConversationId, MessageId, ProviderId, SessionId,
    StoreConfig, WorkspaceId,
};
use ct_core::shared_runtime::{
    AgentPermissionScope, AgentRuntimeStatus, CaptureConfidence, CaptureMessageInput,
    CaptureMethod, ConversationRole, ConversationSearchQuery, ConversationSharingScope,
    CreateConversationInput, LastMessagesQuery, MessageCompletionState, NativeIdentityStatus,
    RegisterAgentInstance, ResolveContextRequest, RuntimeConfig, SessionVerificationEvidence,
    SharedStateRuntime, StartSessionInput, TokenBudgetPreset, compile_context_package,
};
use tempfile::tempdir;

fn pct_ms(samples: &mut [f64], pct: f64) -> f64 {
    samples.sort_by(|a, b| a.total_cmp(b));
    let idx = ((samples.len() as f64) * pct).floor() as usize;
    samples[idx.min(samples.len().saturating_sub(1))]
}

fn seed_corpus(
    store: &mut ContextStore,
    count: usize,
) -> (AgentInstanceId, AgentInstanceId, MessageId) {
    let agy = AgentInstanceId::generate().expect("agy");
    let codex = AgentInstanceId::generate().expect("codex");
    for (inst, prov, name) in [(&agy, "agy", "Agy 01"), (&codex, "codex", "Codex 01")] {
        store
            .register_agent_instance(RegisterAgentInstance {
                agent_id: AgentId::generate().expect("aid"),
                instance_id: inst.clone(),
                provider_id: ProviderId::parse(prov).expect("prov"),
                display_name: name.into(),
                terminal_id: "p1".into(),
                capabilities: Vec::new(),
                permission_scope: AgentPermissionScope::FullConversationShared,
                runtime_status: AgentRuntimeStatus::Active,
                now_ms: 100,
            })
            .expect("reg");
    }
    let ses = SessionId::generate().expect("ses");
    store
        .start_runtime_session(StartSessionInput {
            session_id: ses.clone(),
            instance_id: agy.clone(),
            provider_session_id: None,
            terminal_id: "p1".into(),
            parent_session_id: None,
            current_thread_id: None,
            identity_status: NativeIdentityStatus::Unverified,
            started_at: 101,
        })
        .expect("start");
    store
        .verify_runtime_session(
            &ses,
            SessionVerificationEvidence {
                provider_id: ProviderId::parse("agy").expect("agy"),
                provider_session_id: "native-bench".into(),
                source_method: CaptureMethod::StructuredStream,
                verified_at: 102,
            },
        )
        .expect("verify");
    let conv = ConversationId::generate().expect("conv");
    store
        .create_conversation(CreateConversationInput {
            conversation_id: conv.clone(),
            session_id: ses,
            provider_conversation_id: Some("native-bench".into()),
            thread_id: None,
            sharing_scope: ConversationSharingScope::FullConversationShared,
            started_at: 103,
        })
        .expect("conv");
    let mut target_msg = MessageId::generate().expect("m");
    let mut batch = Vec::with_capacity(500);
    for i in 0..count {
        let mid = MessageId::generate().expect("mid");
        if i == count / 2 {
            target_msg = mid.clone();
        }
        let body = if i % 250 == 0 {
            format!("Phân tích lỗi tracking bàn tay Đặng số {i} trên đường ống SQLite WAL")
        } else {
            format!("Routine conversation message #{i} discussing module architecture and tests.")
        };
        batch.push(CaptureMessageInput {
            message_id: mid,
            conversation_id: conv.clone(),
            role: if i % 2 == 0 {
                ConversationRole::User
            } else {
                ConversationRole::Assistant
            },
            source_timestamp: Some(1_000 + i as i64),
            source_event_id: format!("bench-ev-{i}"),
            body,
            completion: MessageCompletionState::Final,
            capture_method: CaptureMethod::StructuredStream,
            confidence: CaptureConfidence::Verified,
            captured_at: 1_000 + i as i64,
            agent_instance_id: Some(agy.clone()),
        });
        if batch.len() >= 500 {
            store
                .capture_conversation_messages_batch(std::mem::take(&mut batch))
                .expect("batch");
        }
    }
    if !batch.is_empty() {
        store
            .capture_conversation_messages_batch(batch)
            .expect("final batch");
    }
    (agy, codex, target_msg)
}

fn measure_scale(count: usize, iterations: usize) {
    let dir = tempdir().expect("dir");
    let db = dir.path().join("bench.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let t_seed = Instant::now();
    let (_, codex, target_msg) = {
        let mut store = ContextStore::open(&db, StoreConfig::for_app(ws.clone())).expect("open");
        seed_corpus(&mut store, count)
    };
    let seed_ms = t_seed.elapsed().as_secs_f64() * 1000.0;
    let store = ContextStore::open(&db, StoreConfig::for_adapter(ws)).expect("cold");
    let q = || ConversationSearchQuery {
        requesting_instance_id: codex.clone(),
        query: "tracking ban tay dang".into(),
        exact_phrase: false,
        provider_id: None,
        owner_instance_id: None,
        thread_id: None,
        role: None,
        since_ms: None,
        until_ms: None,
        limit: 10,
    };
    let t_cold = Instant::now();
    assert!(
        !store
            .search_conversation_messages(q())
            .expect("cold")
            .is_empty()
    );
    let cold_ms = t_cold.elapsed().as_secs_f64() * 1000.0;
    let (mut ex, mut ft, mut co, mut de) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for _ in 0..iterations {
        let t = Instant::now();
        let _ = store.get_message_by_id(&target_msg, &codex).expect("exact");
        ex.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let _ = store.search_conversation_messages(q()).expect("fts");
        ft.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let b = store
            .resolve_context(ResolveContextRequest {
                requesting_instance_id: codex.clone(),
                prompt: "Agy vừa phân tích lỗi tracking bàn tay như thế nào?".into(),
                thread_id: None,
                now_ms: 999_999,
            })
            .expect("resolve");
        let _ = compile_context_package(&b, TokenBudgetPreset::Standard, &[]);
        co.push(t.elapsed().as_secs_f64() * 1000.0);
        let t = Instant::now();
        let _ = store.get_workspace_delta(&codex, 0, 50).expect("delta");
        de.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!(
        "SCALE={count} seed_ms={seed_ms:.1} disk_kb={} cold_fts_ms={cold_ms:.2} exact_p95={:.2} fts_p95={:.2} compile_p95={:.2} delta_p95={:.2}",
        store.storage_usage().total_bytes / 1024,
        pct_ms(&mut ex, 0.95),
        pct_ms(&mut ft, 0.95),
        pct_ms(&mut co, 0.95),
        pct_ms(&mut de, 0.95),
    );
}

#[test]
fn benchmark_runtime_200_fast_gate() {
    let dir = tempdir().expect("dir");
    let db = dir.path().join("fast.sqlite");
    let ws = WorkspaceId::generate().expect("ws");
    let mut store = ContextStore::open(&db, StoreConfig::for_app(ws)).expect("open");
    let (_, codex, target_msg) = seed_corpus(&mut store, 200);
    let t0 = Instant::now();
    assert!(store.get_message_by_id(&target_msg, &codex).is_ok());
    assert!(t0.elapsed().as_millis() < 50);
    let last = store
        .get_last_n_messages(LastMessagesQuery {
            requesting_instance_id: codex,
            conversation_id: None,
            provider_id: None,
            owner_instance_id: None,
            thread_id: None,
            role: None,
            completed_only: true,
            limit: 20,
        })
        .expect("last");
    assert_eq!(last.len(), 20);
}

#[test]
#[ignore = "extended scale & concurrency benchmark"]
fn benchmark_runtime_scales_and_concurrency() {
    for scale in [1_000usize, 10_000, 100_000] {
        measure_scale(scale, 30);
    }
    for agents in [2usize, 4, 8, 16] {
        let dir = tempdir().expect("dir");
        let rt = Arc::new(
            SharedStateRuntime::new_with_config(
                dir.path().join("b.sock"),
                RuntimeConfig { mcp_enabled: false },
            )
            .expect("rt"),
        );
        let db = dir.path().join("conc.sqlite");
        let ws = WorkspaceId::generate().expect("ws");
        rt.enable_workspace(&ws, &db).expect("en");
        let t0 = Instant::now();
        let hs: Vec<_> = (0..agents)
            .map(|a| {
                let (r, w, d) = (Arc::clone(&rt), ws.clone(), db.clone());
                std::thread::spawn(move || {
                    r.run_on_workspace(&w, &d, 256, move |s| {
                        s.register_agent_instance(RegisterAgentInstance {
                            agent_id: AgentId::generate()?,
                            instance_id: AgentInstanceId::generate()?,
                            provider_id: ProviderId::parse("codex")?,
                            display_name: format!("Agent {a:02}"),
                            terminal_id: format!("p-{a}"),
                            capabilities: Vec::new(),
                            permission_scope: AgentPermissionScope::FullConversationShared,
                            runtime_status: AgentRuntimeStatus::Active,
                            now_ms: 100 + a as i64,
                        })
                    })
                    .expect("reg");
                })
            })
            .collect();
        for h in hs {
            h.join().expect("join");
        }
        println!(
            "CONCURRENCY agents={agents} total_ms={:.2}",
            t0.elapsed().as_secs_f64() * 1000.0
        );
        rt.shutdown();
    }
}
