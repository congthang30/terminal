use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use ct_core::config::workspace_session_slug;
use ct_core::config_types::{AppConfig, SessionState, WorkspaceProfileConfig};

use super::{filter_unloadable_pane_keys, flush_pending_unloads_with};
use crate::app_context::managed_pane_key;
use crate::session_retry::{AutosaveRetryTracker, SaveSessionOutcome};
use crate::session_writer::{
    AutosaveJob, AutosaveJobKind, PendingUnloadSession, SessionWriteCoordinator,
};

fn make_session(name: &str, root: &str, font: u16) -> SessionState {
    let ws = WorkspaceProfileConfig {
        name: name.into(),
        root_path: root.into(),
    };
    let mut s = SessionState::for_workspace(&AppConfig::default(), &ws);
    s.font_size = Some(font);
    s
}

#[test]
fn shutdown_flush_retains_failed_pending_unload_and_succeeds_on_retry() {
    let coord = SessionWriteCoordinator::default();
    let slug_a = workspace_session_slug("Alpha", "/tmp/alpha");
    let recovery = HashSet::new();
    let mut pending = HashMap::new();
    pending.insert(
        slug_a.clone(),
        PendingUnloadSession {
            workspace_name: "Alpha".into(),
            session: make_session("Alpha", "/tmp/alpha", 22),
            seq: 2,
            retry: AutosaveRetryTracker::default(),
        },
    );

    // 1. Shutdown flush fails -> snapshot MUST remain in pending_unloads and Alpha reported failed.
    let failed = flush_pending_unloads_with(&mut pending, &recovery, &coord, |job| {
        coord.execute_job_with(
            job,
            |_| Err("disk full".into()),
            |_, _| Ok(()),
            |_| Ok(true),
        )
    });
    assert_eq!(failed, vec!["Alpha".to_string()]);
    assert_eq!(pending.get(&slug_a).unwrap().session.font_size, Some(22));

    // 2. User clicks Retry Save -> succeeds, writes font=22, and releases pending_unloads!
    let saved_font = std::cell::Cell::new(None);
    let failed_retry = flush_pending_unloads_with(&mut pending, &recovery, &coord, |job| {
        coord.execute_job_with(
            job,
            |s| {
                saved_font.set(s.font_size);
                Ok(())
            },
            |_, _| Ok(()),
            |_| Ok(true),
        )
    });
    assert!(failed_retry.is_empty());
    assert!(pending.is_empty());
    assert_eq!(saved_font.get(), Some(22));
}

#[test]
fn unload_pane_filter_preserves_active_workspace_sharing_same_root() {
    let shared_root = "/projects/terminal";
    let retained: HashSet<String> = [
        managed_pane_key(shared_root, "pane-alpha-agent"),
        managed_pane_key(shared_root, "pane-shared-id"),
    ]
    .into_iter()
    .collect();
    let unloaded = vec![
        managed_pane_key(shared_root, "pane-beta-agent"),
        managed_pane_key(shared_root, "pane-shared-id"),
    ];

    let to_unregister = filter_unloadable_pane_keys(&unloaded, &retained);
    assert_eq!(
        to_unregister,
        vec![managed_pane_key(shared_root, "pane-beta-agent")]
    );
    assert!(!to_unregister.contains(&managed_pane_key(shared_root, "pane-alpha-agent")));
    assert!(!to_unregister.contains(&managed_pane_key(shared_root, "pane-shared-id")));
}

#[test]
fn shutdown_serializes_behind_background_writer_and_preserves_latest_state() {
    let coord = Arc::new(SessionWriteCoordinator::default());
    let slug_a = workspace_session_slug("Alpha", "/tmp/alpha");
    let final_font = Arc::new(Mutex::new(None::<u16>));

    let bg_job = AutosaveJob {
        slug: slug_a.clone(),
        workspace_name: "Alpha".into(),
        seq: 1,
        ws_gen: coord.stamp_workspace(&slug_a),
        global_gen: 0,
        session: make_session("Alpha", "/tmp/alpha", 14),
        kind: AutosaveJobKind::CachedWorkspace,
    };
    let shutdown_job = AutosaveJob {
        slug: slug_a.clone(),
        workspace_name: "Alpha".into(),
        seq: 2,
        ws_gen: coord.stamp_workspace(&slug_a),
        global_gen: 0,
        session: make_session("Alpha", "/tmp/alpha", 24),
        kind: AutosaveJobKind::CachedWorkspace,
    };

    let coord_bg = Arc::clone(&coord);
    let font_bg = Arc::clone(&final_font);
    let handle = std::thread::spawn(move || {
        coord_bg.execute_job_with(
            bg_job,
            |s| {
                *font_bg.lock().unwrap() = s.font_size;
                Ok(())
            },
            |_, _| Ok(()),
            |_| Ok(true),
        )
    });
    let res_shutdown = coord.execute_job_with(
        shutdown_job,
        |s| {
            *final_font.lock().unwrap() = s.font_size;
            Ok(())
        },
        |_, _| Ok(()),
        |_| Ok(true),
    );
    let res_bg = handle.join().unwrap();
    assert_eq!(res_shutdown.outcome, SaveSessionOutcome::Saved);
    assert!(res_bg.stale);
    assert_eq!(*final_font.lock().unwrap(), Some(24));
}

#[test]
fn dirty_recovery_workspace_is_flagged_on_quit_while_clean_recovery_allows_quit() {
    assert!(super::dirty_recovery_workspace_label("Beta", 0, 0).is_none());
    assert!(super::dirty_recovery_workspace_label("Beta", 3, 3).is_none());
    let label = super::dirty_recovery_workspace_label("Beta", 2, 0).expect("dirty recovery");
    assert!(label.contains("Beta"));
    assert!(label.contains("recovery mode"));
}

#[test]
fn quit_save_report_distinguishes_disk_failures_and_recovery_dirty() {
    let clean = super::QuitSaveReport::default();
    assert!(clean.is_clean());

    let recovery_only = super::QuitSaveReport {
        write_failed: Vec::new(),
        recovery_dirty: vec!["Alpha (recovery mode — unsaved in-RAM changes)".into()],
        recovery_dirty_slugs: vec![workspace_session_slug("Alpha", "/tmp/alpha")],
    };
    assert!(!recovery_only.is_clean());
    assert!(recovery_only.write_failed.is_empty());
    assert_eq!(recovery_only.recovery_dirty.len(), 1);
}

#[test]
fn backup_save_recovery_only_targets_confirmed_dirty_slugs() {
    use crate::session_recovery_actions::should_backup_save_recovery_workspace;
    let slug_a = workspace_session_slug("Alpha", "/tmp/alpha");
    let slug_b = workspace_session_slug("Beta", "/tmp/beta");
    let slug_c = workspace_session_slug("Gamma", "/tmp/gamma");
    let confirmed = vec![slug_a.clone()];

    // Alpha is dirty recovery and confirmed -> allowed.
    assert!(should_backup_save_recovery_workspace(
        &slug_a, &confirmed, true, 2, 0
    ));
    // Beta is clean recovery (e.g. externally repaired, no in-RAM edits) -> MUST NOT overwrite.
    assert!(!should_backup_save_recovery_workspace(
        &slug_b, &confirmed, true, 0, 0
    ));
    assert!(!should_backup_save_recovery_workspace(
        &slug_b,
        std::slice::from_ref(&slug_b),
        true,
        0,
        0
    ));
    // Gamma is dirty recovery but not in confirmed list -> MUST NOT overwrite.
    assert!(!should_backup_save_recovery_workspace(
        &slug_c, &confirmed, true, 3, 0
    ));
}
