#![allow(clippy::expect_used, reason = "integration test assertions")]

use std::sync::{Arc, Barrier};

use ct_core::context::{
    Actor, ContextStore, EntryKind, OperationIdentity, PublishInput, SearchInput, StoreConfig,
    WorkspaceId, WorkspaceSnapshotRequest, restore_verified_backup,
};

fn publish_entry(
    store: &mut ContextStore,
    tid: &ct_core::context::ThreadId,
    title: &str,
    body: &str,
) -> i64 {
    store
        .publish(
            &Actor::human("User"),
            &OperationIdentity::mint_manual().expect("op"),
            PublishInput {
                thread_id: tid.clone(),
                kind: EntryKind::Analysis,
                body: body.into(),
                title: Some(title.into()),
                summary: None,
                tags: Vec::new(),
                task_id: None,
                parents: Vec::new(),
                supersedes: None,
                details: None,
                source_turn: None,
                audience_principals: None,
                verification_status: None,
                allow_duplicate_intent: true,
            },
        )
        .expect("publish")
        .committed_revision
}

#[test]
fn p1_07_snapshot_is_atomic_under_concurrent_writes_and_detects_restore_epoch_rotation() {
    let tmp = tempfile::tempdir().expect("tmp");
    let db_path = tmp.path().join("ws_snap").join("context.sqlite");
    let backup_path = tmp.path().join("ws_snap").join("backup.sqlite");
    let ws_id = WorkspaceId::parse("ws_p1_07_snap").expect("ws");

    let mut writer =
        ContextStore::open(&db_path, StoreConfig::for_app(ws_id.clone())).expect("open");
    let thread = writer.create_thread("Sync Thread").expect("thr");
    let rev1 = publish_entry(&mut writer, &thread.id, "Entry 1", "Baseline body 1.");
    writer.backup_to(&backup_path).expect("backup at rev1");

    // Synchronize concurrent writer committing rev2..rev11 while reader captures snapshots.
    let barrier = Arc::new(Barrier::new(2));
    let b_w = Arc::clone(&barrier);
    let db_w = db_path.clone();
    let ws_w = ws_id.clone();
    let tid_w = thread.id.clone();
    let writer_handle = std::thread::spawn(move || {
        let mut w = ContextStore::open(&db_w, StoreConfig::for_adapter(ws_w)).expect("open w");
        b_w.wait();
        for i in 2..=11 {
            let _ = publish_entry(&mut w, &tid_w, &format!("Entry {i}"), &format!("Body {i}"));
        }
    });

    let reader = ContextStore::open(&db_path, StoreConfig::for_adapter(ws_id.clone())).expect("r");
    let human = Actor::human("User");
    barrier.wait();
    for _ in 0..30 {
        let snap = reader
            .read_workspace_snapshot(
                &human,
                WorkspaceSnapshotRequest {
                    include_archived: false,
                    preferred_thread: Some(thread.id.clone()),
                    search_input: SearchInput {
                        limit: Some(20),
                        ..SearchInput::default()
                    },
                },
            )
            .expect("snapshot");
        // INVARIANT: every entry in snapshot has created_revision <= snap.current_revision,
        // AND the count of entries matches the exact revision watermark (rev1 == 1 entry,
        // rev1+k == 1+k entries — NEVER entries from rev R paired with revision R+1!).
        let expected_entries = usize::try_from(snap.current_revision - rev1 + 1).expect("count");
        assert_eq!(
            snap.entries.len(),
            expected_entries,
            "snapshot revision {} disagreed with entry count {} (skew detected!)",
            snap.current_revision,
            snap.entries.len()
        );
    }
    writer_handle.join().expect("join writer");

    // Final snapshot must converge to all 11 entries.
    let converged = reader
        .read_workspace_snapshot(
            &human,
            WorkspaceSnapshotRequest {
                include_archived: false,
                preferred_thread: Some(thread.id.clone()),
                search_input: SearchInput {
                    limit: Some(20),
                    ..SearchInput::default()
                },
            },
        )
        .expect("final snap");
    assert_eq!(converged.entries.len(), 11);
    let pre_restore_epoch = converged.store_epoch.clone();
    let pre_restore_rev = converged.current_revision;
    drop(reader);
    drop(writer);

    // Restore earlier backup: revision rolls BACKWARD and store_epoch rotates!
    let restored_epoch = restore_verified_backup(
        &backup_path,
        &db_path,
        &ws_id,
        ct_core::context::ContextClock::System.now_ms(),
    )
    .expect("restore");
    assert_ne!(restored_epoch, pre_restore_epoch);
    let post_reader = ContextStore::open(&db_path, StoreConfig::for_app(ws_id)).expect("reopen");
    let post_snap = post_reader
        .read_workspace_snapshot(
            &human,
            WorkspaceSnapshotRequest {
                include_archived: false,
                preferred_thread: Some(thread.id),
                search_input: SearchInput {
                    limit: Some(20),
                    ..SearchInput::default()
                },
            },
        )
        .expect("post restore snap");
    assert_ne!(post_snap.store_epoch, pre_restore_epoch);
    assert!(
        post_snap.current_revision < pre_restore_rev,
        "restore rollback must be detectable via (store_epoch, revision) != last"
    );
    assert_eq!(post_snap.entries.len(), 1);
}
