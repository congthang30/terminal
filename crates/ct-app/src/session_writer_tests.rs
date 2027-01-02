use super::*;
use ct_core::config::workspace_session_slug;
use ct_core::config_types::{AppConfig, WorkspaceProfileConfig};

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
fn stale_delayed_autosave_cannot_overwrite_newer_workspace_or_global_session() {
    let coord = SessionWriteCoordinator::default();
    let slug_a = workspace_session_slug("Alpha", "/tmp/alpha");
    let slug_b = workspace_session_slug("Beta", "/tmp/beta");

    let disk_local = std::cell::RefCell::new(HashMap::<String, SessionState>::new());
    let disk_global = std::cell::RefCell::new(Option::<SessionState>::None);

    let delayed_alpha = AutosaveJob {
        slug: slug_a.clone(),
        workspace_name: "Alpha".into(),
        seq: 1,
        ws_gen: coord.stamp_workspace(&slug_a),
        global_gen: coord.stamp_global(),
        session: make_session("Alpha", "/tmp/alpha", 14),
        kind: AutosaveJobKind::ActiveWorkspace {
            global_protected: false,
        },
    };
    let fresh_alpha = AutosaveJob {
        slug: slug_a.clone(),
        workspace_name: "Alpha".into(),
        seq: 2,
        ws_gen: coord.stamp_workspace(&slug_a),
        global_gen: coord.stamp_global(),
        session: make_session("Alpha", "/tmp/alpha", 22),
        kind: AutosaveJobKind::ActiveWorkspace {
            global_protected: false,
        },
    };
    let fresh_beta = AutosaveJob {
        slug: slug_b.clone(),
        workspace_name: "Beta".into(),
        seq: 1,
        ws_gen: coord.stamp_workspace(&slug_b),
        global_gen: coord.stamp_global(),
        session: make_session("Beta", "/tmp/beta", 16),
        kind: AutosaveJobKind::ActiveWorkspace {
            global_protected: false,
        },
    };

    for job in [fresh_alpha, fresh_beta, delayed_alpha] {
        let slug = job.slug.clone();
        let res = coord.execute_job_with(
            job,
            |s| {
                disk_local.borrow_mut().insert(slug.clone(), s.clone());
                Ok(())
            },
            |s, global_protected| {
                disk_local.borrow_mut().insert(slug.clone(), s.clone());
                if !global_protected {
                    *disk_global.borrow_mut() = Some(s.clone());
                }
                Ok(())
            },
            |s| {
                *disk_global.borrow_mut() = Some(s.clone());
                Ok(true)
            },
        );
        assert_eq!(res.outcome, SaveSessionOutcome::Saved);
    }

    assert_eq!(
        disk_local.borrow().get(&slug_a).unwrap().font_size,
        Some(22)
    );
    assert_eq!(
        disk_global.borrow().as_ref().unwrap().active_workspace,
        "Beta"
    );
}

#[test]
fn stale_callback_result_cannot_clear_newer_global_retry_or_protection() {
    let coord = SessionWriteCoordinator::default();
    let slug_a = workspace_session_slug("Alpha", "/tmp/alpha");
    let now = std::time::Instant::now();

    let job_a = AutosaveJob {
        slug: slug_a.clone(),
        workspace_name: "Alpha".into(),
        seq: 1,
        ws_gen: coord.stamp_workspace(&slug_a),
        global_gen: coord.stamp_global(),
        session: make_session("Alpha", "/tmp/alpha", 14),
        kind: AutosaveJobKind::ActiveWorkspace {
            global_protected: true,
        },
    };
    let res_a = coord.execute_job_with(job_a, |_| Ok(()), |_, _| Ok(()), |_| Ok(true));
    assert!(res_a.global_lifted);

    let job_b = AutosaveJob {
        slug: slug_a.clone(),
        workspace_name: "Alpha".into(),
        seq: 2,
        ws_gen: coord.stamp_workspace(&slug_a),
        global_gen: coord.stamp_global(),
        session: make_session("Alpha", "/tmp/alpha", 18),
        kind: AutosaveJobKind::ActiveWorkspace {
            global_protected: true,
        },
    };
    let res_b = coord.execute_job_with(
        job_b,
        |_| Ok(()),
        |_, _| Ok(()),
        |_| Err("global disk full".into()),
    );
    assert_eq!(res_b.outcome, SaveSessionOutcome::SavedLocalGlobalPending);

    let mut global_retry = crate::session_retry::AutosaveRetryTracker::default();
    let mut global_protected = true;
    let wait = global_retry.record_failure(0, now).unwrap();

    assert!(coord.is_workspace_stale(&res_a.slug, res_a.ws_gen));
    assert!(coord.is_global_stale(res_a.global_gen));
    if !coord.is_global_stale(res_a.global_gen) {
        global_retry.record_success(0);
        global_protected = false;
    }
    assert!(global_protected);
    assert!(global_retry.pending_retry);
    assert!(global_retry.should_attempt(0, now + wait));
}
