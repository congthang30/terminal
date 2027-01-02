use std::fs;
use std::path::PathBuf;

use super::*;

fn unique_temp_dir(label: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ct-terminal-{label}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn ws_cfg(name: &str, root: &str) -> WorkspaceProfileConfig {
    WorkspaceProfileConfig {
        name: name.to_string(),
        root_path: root.to_string(),
    }
}

fn make_pane(id: &str, cwd: &str) -> crate::config_types::SavedPaneState {
    crate::config_types::SavedPaneState {
        id: id.into(),
        title: id.into(),
        icon: "terminal".into(),
        watermark: "none".into(),
        cwd: cwd.into(),
        startup_cmd: None,
        ratio: 100.0,
    }
}

#[test]
fn mismatched_workspace_local_file_is_rejected_and_preserves_global() {
    let dir = unique_temp_dir("ws-identity-mismatch");
    let (ws_b, ws_c) = (ws_cfg("Beta", "/tmp/beta"), ws_cfg("Gamma", "/tmp/gamma"));
    let cfg = AppConfig {
        profile_name: ws_b.name.clone(),
        workspace_root: ws_b.root_path.clone(),
        workspaces: vec![ws_b.clone(), ws_c.clone()],
        ..AppConfig::default()
    };

    // Valid global session.toml belongs to Beta (1 pane, font 22).
    let mut valid_b = SessionState::for_workspace(&cfg, &ws_b);
    valid_b.font_size = Some(22);
    valid_b.panes.push(make_pane("pane-beta", &ws_b.root_path));
    let global_path = dir.join(SESSION_FILE_NAME);
    write_toml_atomic(&global_path, &valid_b).unwrap();

    // Corrupt/wrong-workspace sessions/beta-*.toml contains Gamma's 0-pane session.
    let path_b = workspace_session_path(&dir, &ws_b.name, &ws_b.root_path);
    let sess_c = SessionState::for_workspace(&cfg, &ws_c);
    write_toml_atomic(&path_b, &sess_c).unwrap();

    // 1. Direct local load for Beta must reject Gamma's data.
    assert!(load_workspace_session_in(&dir, &cfg, &ws_b).is_err());

    // 2. Global recovery must NOT lift protection while Beta's local file holds Gamma.
    assert!(!try_recover_global_session_in(&dir, &sess_c).unwrap());
    let still_global_b: SessionState =
        toml::from_str(&fs::read_to_string(&global_path).unwrap()).unwrap();
    assert_eq!(still_global_b.active_workspace, "Beta");
    assert_eq!(still_global_b.panes.len(), 1);
    assert_eq!(still_global_b.panes[0].id, "pane-beta");

    // 3. Startup recovery with valid global Beta backs up mismatched local file and restores Beta.
    let outcome = load_or_create_session_with_state_in(&dir, &cfg).unwrap();
    assert_eq!(outcome.session.active_workspace, "Beta");
    assert_eq!(outcome.session.panes[0].id, "pane-beta");
    let repaired_b = load_workspace_session_in(&dir, &cfg, &ws_b).unwrap();
    assert_eq!(repaired_b.active_workspace, "Beta");
    assert_eq!(repaired_b.panes[0].id, "pane-beta");

    // 4. Now that Beta's local file is valid and matches Beta, global recovery succeeds cleanly.
    assert!(try_recover_global_session_in(&dir, &sess_c).unwrap());

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn external_repair_after_recovery_is_never_overwritten_by_empty_fallback() {
    let dir = unique_temp_dir("external-repair-recovery");
    let ws_b = ws_cfg("Beta", "/tmp/beta");
    let cfg = AppConfig {
        profile_name: ws_b.name.clone(),
        workspace_root: ws_b.root_path.clone(),
        workspaces: vec![ws_b.clone()],
        ..AppConfig::default()
    };

    // Workspace B starts corrupted -> load fails -> runtime enters recovery with empty fallback.
    let path_b = workspace_session_path(&dir, &ws_b.name, &ws_b.root_path);
    fs::create_dir_all(path_b.parent().unwrap()).unwrap();
    fs::write(&path_b, "broken = [").unwrap();
    assert!(load_workspace_session_in(&dir, &cfg, &ws_b).is_err());
    let empty_fallback = SessionState::for_workspace(&cfg, &ws_b);

    // User externally repairs sessions/beta-*.toml with valid 1-pane, 25px session.
    let mut repaired_b = SessionState::for_workspace(&cfg, &ws_b);
    repaired_b.font_size = Some(25);
    repaired_b
        .panes
        .push(make_pane("pane-repaired", &ws_b.root_path));
    write_toml_atomic(&path_b, &repaired_b).unwrap();

    // While fallback runtime remains in recovery (e.g. busy panes), writes stay blocked.
    assert!(save_session_with_policy_in(&dir, &empty_fallback, true, false).is_err());
    let loaded = load_workspace_session_in(&dir, &cfg, &ws_b).unwrap();
    assert_eq!(loaded.font_size, Some(25));
    assert_eq!(loaded.panes.len(), 1);
    assert_eq!(loaded.panes[0].id, "pane-repaired");

    // Once repaired session is loaded into runtime, saving preserves the repaired data.
    save_session_with_policy_in(&dir, &loaded, false, false).unwrap();
    let reloaded = load_workspace_session_in(&dir, &cfg, &ws_b).unwrap();
    assert_eq!(reloaded.font_size, Some(25));
    assert_eq!(reloaded.panes[0].id, "pane-repaired");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn missing_workspace_file_is_not_created_by_readonly_recovery_probe() {
    let dir = unique_temp_dir("readonly-recovery-probe");
    let ws_b = ws_cfg("Beta", "/tmp/beta");
    let cfg = AppConfig {
        profile_name: ws_b.name.clone(),
        workspace_root: ws_b.root_path.clone(),
        workspaces: vec![ws_b.clone()],
        ..AppConfig::default()
    };
    let path_b = workspace_session_path(&dir, &ws_b.name, &ws_b.root_path);
    assert!(!path_b.exists());

    // Missing file must return Ok(None) and must NOT create an empty session file on disk.
    assert!(
        read_existing_workspace_session_in(&dir, &ws_b)
            .unwrap()
            .is_none()
    );
    assert!(!path_b.exists());

    // Corrupt file must return Err without touching the file.
    fs::create_dir_all(path_b.parent().unwrap()).unwrap();
    fs::write(&path_b, "broken = [").unwrap();
    assert!(read_existing_workspace_session_in(&dir, &ws_b).is_err());

    // Valid repaired file matching workspace identity returns Ok(Some(repaired)).
    let mut repaired = SessionState::for_workspace(&cfg, &ws_b);
    repaired.font_size = Some(24);
    repaired.panes.push(make_pane("pane-ok", &ws_b.root_path));
    write_toml_atomic(&path_b, &repaired).unwrap();
    let probed = read_existing_workspace_session_in(&dir, &ws_b)
        .unwrap()
        .expect("repaired session should be returned");
    assert_eq!(probed.font_size, Some(24));
    assert_eq!(probed.panes[0].id, "pane-ok");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn save_workspace_session_with_backup_preserves_original_and_writes_live_session() {
    let dir = unique_temp_dir("backup-and-save-recovery");
    let ws_b = ws_cfg("Beta", "/tmp/beta");
    let cfg = AppConfig {
        profile_name: ws_b.name.clone(),
        workspace_root: ws_b.root_path.clone(),
        workspaces: vec![ws_b.clone()],
        ..AppConfig::default()
    };
    let path_b = workspace_session_path(&dir, &ws_b.name, &ws_b.root_path);
    fs::create_dir_all(path_b.parent().unwrap()).unwrap();
    let corrupt = "broken beta = [";
    fs::write(&path_b, corrupt).unwrap();

    let mut live = SessionState::for_workspace(&cfg, &ws_b);
    live.font_size = Some(23);
    live.panes.push(make_pane("pane-live", &ws_b.root_path));
    let bak = save_workspace_session_with_backup_in(&dir, &live)
        .unwrap()
        .expect("expected timestamped backup of corrupt workspace session");
    assert_eq!(fs::read_to_string(&bak).unwrap(), corrupt);

    let reloaded = load_workspace_session_in(&dir, &cfg, &ws_b).unwrap();
    assert_eq!(reloaded.font_size, Some(23));
    assert_eq!(reloaded.panes[0].id, "pane-live");
    fs::remove_dir_all(&dir).unwrap();
}
