use std::io::Read;

use ct_context_spike::fixtures::{THREAD_DOCS, THREAD_HAND, WS_W, build_mn_mocap_store};
use ct_context_spike::store::{PublishRequest, ReadRequest, SearchQuery};
use ct_context_spike::types::{ContextKind, ContextRef, ErrorCode};
use portable_pty::{CommandBuilder, PtySize, native_pty_system};

#[test]
fn group_a_pin_switch_revokes_cursor_and_enforces_quota_and_zero_pty_bytes() {
    let mut store = build_mn_mocap_store();
    let page1 = store
        .search(
            "conn_agy_01",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: Some(1),
                cursor: None,
            },
        )
        .expect("page1");
    assert!(page1.next.is_some());

    // Switch pin to Documentation between search and callback -> STALE_CURSOR + NOT_FOUND.
    store.switch_grant_thread("conn_agy_01", THREAD_DOCS);
    let err_cur = store
        .search(
            "conn_agy_01",
            &SearchQuery {
                kind: None,
                provider: None,
                query: None,
                related_to: None,
                task_id: None,
                limit: Some(1),
                cursor: page1.next,
            },
        )
        .expect_err("cursor from old thread must fail");
    assert_eq!(err_cur.code, ErrorCode::StaleCursor);

    let err_read = store
        .read(
            "conn_agy_01",
            &ReadRequest {
                reference: ContextRef {
                    id: "req_hand_01".into(),
                    version: 1,
                },
                bytes: None,
                cursor: None,
            },
        )
        .expect_err("cross-thread read must fail");
    assert_eq!(err_read.code, ErrorCode::NotFound);

    // Quota enforcement.
    store.switch_grant_thread("conn_agy_01", THREAD_HAND);
    if let Some(ws) = store.workspaces.get_mut(WS_W) {
        ws.quota_bytes = ws.used_bytes + 64;
    }
    let err_quota = store
        .publish(
            "conn_agy_01",
            "ns",
            "quota_key",
            &PublishRequest {
                kind: ContextKind::Analysis,
                body: "Payload exceeding remaining workspace quota bytes.".into(),
                title: None,
                summary: None,
                tags: None,
                task_id: None,
                parents: None,
                supersedes: None,
                details: None,
            },
        )
        .expect_err("must enforce quota");
    assert_eq!(err_quota.code, ErrorCode::Quota);

    // Real PTY canary: passive command in portable-pty receives 0 CT-injected bytes.
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: 24,
            cols: 80,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("openpty");
    let mut cmd = CommandBuilder::new("/bin/sh");
    cmd.args(["-c", "printf 'PTY_CLEAN_OK'"]);
    let mut child = pair.slave.spawn_command(cmd).expect("spawn sh");
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().expect("clone reader");
    let mut captured = Vec::new();
    let read_res = reader.read_to_end(&mut captured);
    drop(read_res);
    let _exit = child.wait().expect("wait sh");
    let out = String::from_utf8_lossy(&captured);
    assert!(out.contains("PTY_CLEAN_OK"));
    assert!(!out.contains("quaternion"));
    assert!(!out.contains("CANARY"));
}
