#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{
    Actor, AgentInstanceId, ConnectionId, ContextClock, ContextErrorCode, ContextStore,
    ConversationKey, CreateGrantInput, DEFAULT_GRANT_TTL_MS, EntryKind, EntrySource, GrantScope,
    OperationIdentity, ProviderId, PublishInput, ReadInput, SINGLE_DOC_TTL_MS, SearchInput,
    StoreConfig, WorkspaceId,
};

fn mem_store(clock: ContextClock) -> ContextStore {
    let ws = WorkspaceId::parse("ws_page").expect("ws id");
    let mut cfg = StoreConfig::for_app(ws);
    cfg.clock = clock;
    ContextStore::open_in_memory(cfg).expect("open mem store")
}

fn bind_agent(
    store: &mut ContextStore,
    thread_id: &ct_core::context::ThreadId,
    principal: &str,
    scope: GrantScope,
    ttl_ms: i64,
) -> Actor {
    let inst = AgentInstanceId::generate().expect("inst");
    let conn = ConnectionId::generate().expect("conn");
    let conv = ConversationKey::generate().expect("conv");
    let grant = store
        .grant_access(CreateGrantInput {
            thread_id: thread_id.clone(),
            principal: principal.to_string(),
            instance_id: inst,
            connection_id: conn.clone(),
            conversation_key: Some(conv.clone()),
            scope,
            ttl_ms,
        })
        .expect("grant");
    Actor::bound_agent(
        grant.id,
        principal,
        principal,
        Some(ProviderId::parse("agy").expect("prov")),
        conn,
        Some(conv),
        EntrySource::Tool,
    )
}

fn pub_input(thread_id: &ct_core::context::ThreadId, kind: EntryKind, body: &str) -> PublishInput {
    PublishInput {
        thread_id: thread_id.clone(),
        kind,
        body: body.to_string(),
        title: None,
        summary: None,
        tags: Vec::new(),
        task_id: None,
        parents: Vec::new(),
        supersedes: None,
        details: None,
        source_turn: None,
        audience_principals: None,
        verification_status: None,
        allow_duplicate_intent: false,
    }
}

#[test]
fn utf8_vietnamese_pagination_single_doc_grant_and_notice_keyset_poll() {
    let clock = ContextClock::fake(1_798_761_600_000);
    let mut store = mem_store(clock.clone());
    let thread = store.create_thread("Tiếng Việt").expect("thread");
    let human = Actor::human("User");
    let long_vn = "Phân tích chuyển động bàn tay bị giật mạnh ở khớp cổ tay. ".repeat(20);
    let rec = store
        .publish(
            &human,
            &OperationIdentity::mint_manual().expect("op"),
            pub_input(&thread.id, EntryKind::Analysis, &long_vn),
        )
        .expect("publish");

    let reader = bind_agent(
        &mut store,
        &thread.id,
        "agy-01",
        GrantScope::read_only(),
        DEFAULT_GRANT_TTL_MS,
    );
    let mut assembled = String::new();
    let mut cursor = None;
    loop {
        let page = store
            .read_actionable(
                &reader,
                ReadInput {
                    thread_id: thread.id.clone(),
                    entry_ref: rec.entry_ref.clone(),
                    bytes: Some(128),
                    cursor,
                },
            )
            .expect("read page");
        assembled.push_str(&page.body);
        if !page.truncated {
            assert!(page.next.is_none());
            break;
        }
        cursor = page.next;
    }
    assert_eq!(assembled, long_vn);

    // Single-document grant allows reading exact ref ONCE and never lists others.
    let _other = store
        .publish(
            &human,
            &OperationIdentity::mint_manual().expect("op"),
            pub_input(&thread.id, EntryKind::Decision, "Other secret decision"),
        )
        .expect("other");
    let unverified = bind_agent(
        &mut store,
        &thread.id,
        "unverified-01",
        GrantScope::single_document(rec.entry_ref.clone()),
        SINGLE_DOC_TTL_MS,
    );
    let s = store
        .search(&unverified, &thread.id, SearchInput::default())
        .expect("single-doc search");
    assert_eq!(s.items.len(), 1);
    assert_eq!(s.items[0].entry_ref, rec.entry_ref);

    let first_read = store
        .read_actionable(
            &unverified,
            ReadInput {
                thread_id: thread.id.clone(),
                entry_ref: rec.entry_ref.clone(),
                bytes: Some(8192),
                cursor: None,
            },
        )
        .expect("single doc read");
    assert!(first_read.next.is_none());

    let second_read = store.read_actionable(
        &unverified,
        ReadInput {
            thread_id: thread.id.clone(),
            entry_ref: rec.entry_ref,
            bytes: None,
            cursor: None,
        },
    );
    assert_eq!(
        second_read.err().map(|e| e.code),
        Some(ContextErrorCode::Denied)
    );

    // Keyset change_notice polling returns strictly monotonic (rev, ordinal) pairs.
    let notices = store.poll_notices(0, -1, 100).expect("notices");
    assert!(notices.len() >= 4);
    for pair in notices.windows(2) {
        let left = (pair[0].workspace_revision, pair[0].ordinal);
        let right = (pair[1].workspace_revision, pair[1].ordinal);
        assert!(left < right);
    }
}
