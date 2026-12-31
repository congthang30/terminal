#![allow(clippy::expect_used, reason = "integration test assertions")]

use ct_core::context::{ContextStore, ConversationId, StoreConfig, WorkspaceId};
use ct_core::shared_runtime::sync_workspace_native_sessions_report_in;
use std::fs;

#[test]
fn sync_skips_deleted_conversation_and_continues_with_other_sessions() {
    let dir = tempfile::tempdir().expect("tmp");
    let root = dir.path();
    let sessions = root.join("sessions/2026/12/31");
    fs::create_dir_all(&sessions).expect("sessions");
    let db = root.join("context.sqlite");
    let mut store = ContextStore::open(
        &db,
        StoreConfig::for_app(WorkspaceId::generate().expect("ws")),
    )
    .expect("open");
    store.set_workspace_enabled(true).expect("enable");
    let meta = serde_json::json!({"type":"session_meta","payload":{"cwd":root}});
    let msg = |text: &str| serde_json::json!({"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]}});
    let first = sessions.join("rollout-first.jsonl");
    fs::write(&first, format!("{meta}\n{}\n{}\n", msg("one"), msg("two"))).expect("first");
    let sync = |s: &mut ContextStore| {
        sync_workspace_native_sessions_report_in(s, root, root, root, root, s.now_ms())
            .expect("sync")
    };
    assert_eq!(sync(&mut store).inserted_messages, 2);
    let conn = rusqlite::Connection::open(&db).expect("db");
    let id = delete_first_conversation(&mut store, &conn);
    let report = sync(&mut store);
    assert_eq!(report.failed_sessions, 0, "{report:?}");
    assert_eq!(report.inserted_messages, 0);
    fs::write(
        sessions.join("rollout-second.jsonl"),
        format!("{meta}\n{}\n", msg("active")),
    )
    .expect("second");
    let report = sync(&mut store);
    assert_eq!(report.failed_sessions, 0, "{report:?}");
    assert_eq!(report.inserted_messages, 1);
    assert_still_deleted(&conn, id);
}

fn delete_first_conversation(store: &mut ContextStore, conn: &rusqlite::Connection) -> String {
    let id: String = conn
        .query_row("SELECT conversation_id FROM conversation", [], |r| r.get(0))
        .expect("id");
    assert!(
        store
            .delete_conversation(
                &ConversationId::parse(&id).expect("conversation"),
                None,
                store.now_ms()
            )
            .expect("delete")
    );
    id
}

fn assert_still_deleted(conn: &rusqlite::Connection, id: String) {
    let visible: i64 = conn
        .query_row(
            "SELECT count(*) FROM conversation WHERE conversation_id=?1 AND deleted_ms IS NULL",
            [id],
            |r| r.get(0),
        )
        .expect("visible");
    assert_eq!(visible, 0);
}
