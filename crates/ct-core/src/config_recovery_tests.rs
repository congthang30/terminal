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

#[test]
fn recovery_guard_blocks_unconfirmed_writes_and_backs_up_on_confirm() {
    let dir = unique_temp_dir("recovery-guard");
    let broken_toml = r#"
profileName = "Broken"
workspaceRoot = "/tmp/broken"
fontSize = 14

[[workspaces]]
name = "Broken"
rootPath = "/tmp/broken"

[shortcuts]
new_pane = "Ctrl+Shift+P"
command_palette = "Ctrl+Shift+P"
"#;
    let cfg_path = dir.join(CONFIG_FILE_NAME);
    fs::write(&cfg_path, broken_toml).unwrap();
    assert!(load_or_create_config_in(&dir).is_err());

    let mut fallback = AppConfig::default();
    fallback.workspaces.push(ws_cfg("Added", "/tmp/added"));
    // Unconfirmed write (e.g. Add Workspace or unconfirmed Save) must fail and preserve disk file.
    assert!(save_config_guarded_in(&dir, &fallback, true, false).is_err());
    assert_eq!(fs::read_to_string(&cfg_path).unwrap(), broken_toml);

    // Confirmed overwrite creates a timestamped backup before atomic save.
    let bak1 = save_config_guarded_in(&dir, &fallback, true, true)
        .unwrap()
        .expect("first backup path should be created");
    assert_eq!(fs::read_to_string(&bak1).unwrap(), broken_toml);
    let reloaded = load_or_create_config_in(&dir).unwrap();
    assert_eq!(reloaded.workspaces.len(), fallback.workspaces.len());

    // A second consecutive recovery must NOT overwrite the first backup.
    let second_broken = "not valid toml = [";
    fs::write(&cfg_path, second_broken).unwrap();
    let bak2 = save_config_guarded_in(&dir, &fallback, true, true)
        .unwrap()
        .expect("second backup path should be created");
    assert_ne!(bak1, bak2);
    assert_eq!(fs::read_to_string(&bak1).unwrap(), broken_toml);
    assert_eq!(fs::read_to_string(&bak2).unwrap(), second_broken);

    fs::remove_dir_all(&dir).unwrap();
}

fn ws_cfg(name: &str, root: &str) -> WorkspaceProfileConfig {
    WorkspaceProfileConfig {
        name: name.to_string(),
        root_path: root.to_string(),
    }
}

#[test]
fn adding_workspace_while_on_b_preserves_workspace_a_and_b_sessions() {
    let dir = unique_temp_dir("ws-isolation");
    let (ws_a, ws_b, ws_c) = (
        ws_cfg("Alpha", "/tmp/alpha"),
        ws_cfg("Beta", "/tmp/beta"),
        ws_cfg("Gamma", "/tmp/gamma"),
    );
    let mut cfg = AppConfig {
        profile_name: ws_a.name.clone(),
        workspace_root: ws_a.root_path.clone(),
        workspaces: vec![ws_a.clone(), ws_b.clone()],
        ..AppConfig::default()
    };
    let mut sess_a = SessionState::for_workspace(&cfg, &ws_a);
    sess_a.panes.push(make_pane("pane-a", &ws_a.root_path));
    save_session_in(&dir, &sess_a).unwrap();

    let mut sess_b = SessionState::for_workspace(&cfg, &ws_b);
    sess_b.panes.push(make_pane("pane-b", &ws_b.root_path));
    save_session_in(&dir, &sess_b).unwrap();

    // Active runtime is B; adding C saves config (where default is still A) and saves B under B.
    cfg.workspaces.push(ws_c.clone());
    save_config_guarded_in(&dir, &cfg, false, false).unwrap();
    save_session_in(&dir, &sess_b).unwrap();
    let _sess_c = load_workspace_session_in(&dir, &cfg, &ws_c).unwrap();

    let restored_a = load_workspace_session_in(&dir, &cfg, &ws_a).unwrap();
    let restored_b = load_workspace_session_in(&dir, &cfg, &ws_b).unwrap();
    assert_eq!(restored_a.panes[0].id, "pane-a");
    assert_eq!(restored_b.panes[0].id, "pane-b");

    fs::remove_dir_all(&dir).unwrap();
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

fn demo_cfg_and_session(
    pane_id: &str,
    font: u16,
) -> (AppConfig, WorkspaceProfileConfig, SessionState) {
    let ws = ws_cfg("Demo", "/tmp/demo");
    let cfg = AppConfig {
        profile_name: ws.name.clone(),
        workspace_root: ws.root_path.clone(),
        workspaces: vec![ws.clone()],
        ..AppConfig::default()
    };
    let mut sess = SessionState::for_workspace(&cfg, &ws);
    sess.font_size = Some(font);
    sess.focused_pane_id = pane_id.to_string();
    sess.panes.push(make_pane(pane_id, &ws.root_path));
    (cfg, ws, sess)
}

#[test]
fn missing_global_session_restores_existing_workspace_session_without_overwriting() {
    let dir = unique_temp_dir("missing-global-session");
    let (cfg, ws, saved) = demo_cfg_and_session("pane-c", 22);
    save_session_in(&dir, &saved).unwrap();

    fs::remove_file(dir.join(SESSION_FILE_NAME)).unwrap();
    let restored = load_or_create_session_in(&dir, &cfg).unwrap();
    assert_eq!(restored.font_size, Some(22));
    assert_eq!(restored.panes[0].id, "pane-c");
    assert_eq!(
        load_workspace_session_in(&dir, &cfg, &ws).unwrap().panes[0].id,
        "pane-c"
    );
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn corrupted_workspace_session_when_global_missing_returns_error_without_overwriting() {
    let dir = unique_temp_dir("corrupt-ws-session");
    let (cfg, ws, _) = demo_cfg_and_session("pane-x", 16);
    let ws_path = workspace_session_path(&dir, &ws.name, &ws.root_path);
    fs::create_dir_all(ws_path.parent().unwrap()).unwrap();
    let corrupt = "not valid = [ toml";
    fs::write(&ws_path, corrupt).unwrap();

    assert!(load_or_create_session_in(&dir, &cfg).is_err());
    assert_eq!(fs::read_to_string(&ws_path).unwrap(), corrupt);
    assert!(!dir.join(SESSION_FILE_NAME).exists());

    // Recovery mode guard must block autosave from overwriting the corrupt session file.
    let fallback = SessionState::from_config(&cfg);
    assert!(save_session_with_policy_in(&dir, &fallback, true, false).is_err());
    assert_eq!(fs::read_to_string(&ws_path).unwrap(), corrupt);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn corrupted_global_session_recovers_valid_workspace_session_and_backs_up() {
    let dir = unique_temp_dir("corrupt-global-session");
    let (cfg, _, saved) = demo_cfg_and_session("pane-live", 20);
    save_session_in(&dir, &saved).unwrap();

    let corrupt_global = "corrupt = [";
    fs::write(dir.join(SESSION_FILE_NAME), corrupt_global).unwrap();

    let restored = load_or_create_session_in(&dir, &cfg).unwrap();
    assert_eq!(restored.font_size, Some(20));
    assert_eq!(restored.panes[0].id, "pane-live");

    let has_backup = fs::read_dir(&dir).unwrap().flatten().any(|e| {
        e.file_name()
            .to_string_lossy()
            .starts_with("session.toml.bak.")
            && fs::read_to_string(e.path()).ok().as_deref() == Some(corrupt_global)
    });
    assert!(has_backup, "expected backup of corrupted session.toml");
    fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn unwritable_global_session_still_returns_valid_workspace_session() {
    use std::os::unix::fs::PermissionsExt;
    let dir = unique_temp_dir("blocked-global-tmp");
    let (cfg, _, saved) = demo_cfg_and_session("pane-keep", 21);
    save_session_in(&dir, &saved).unwrap();
    fs::remove_file(dir.join(SESSION_FILE_NAME)).unwrap();

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
    let restored = load_or_create_session_in(&dir, &cfg).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(restored.font_size, Some(21));
    assert_eq!(restored.panes[0].id, "pane-keep");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn per_workspace_recovery_protects_corrupt_workspace_while_saving_healthy_workspaces() {
    let dir = unique_temp_dir("per-ws-recovery");
    let (ws_a, ws_b) = (ws_cfg("Alpha", "/tmp/alpha"), ws_cfg("Beta", "/tmp/beta"));
    let cfg = AppConfig {
        profile_name: ws_a.name.clone(),
        workspace_root: ws_a.root_path.clone(),
        workspaces: vec![ws_a.clone(), ws_b.clone()],
        ..AppConfig::default()
    };
    let path_a = workspace_session_path(&dir, &ws_a.name, &ws_a.root_path);
    fs::create_dir_all(path_a.parent().unwrap()).unwrap();
    let corrupt_a = "corrupt alpha = [";
    fs::write(&path_a, corrupt_a).unwrap();
    assert!(load_workspace_session_in(&dir, &cfg, &ws_a).is_err());
    let fallback_a = SessionState::for_workspace(&cfg, &ws_a);
    assert!(save_workspace_session_guarded_in(&dir, &fallback_a, true).is_err());
    assert!(save_session_with_policy_in(&dir, &fallback_a, true, false).is_err());
    assert_eq!(fs::read_to_string(&path_a).unwrap(), corrupt_a);
    let global_path = dir.join(SESSION_FILE_NAME);
    let protected_global = "protected global = [";
    fs::write(&global_path, protected_global).unwrap();
    let mut sess_b = SessionState::for_workspace(&cfg, &ws_b);
    sess_b.font_size = Some(19);
    sess_b.panes.push(make_pane("pane-b", &ws_b.root_path));
    save_session_with_policy_in(&dir, &sess_b, false, true).unwrap();
    let reloaded_b = load_workspace_session_in(&dir, &cfg, &ws_b).unwrap();
    assert_eq!(
        (reloaded_b.font_size, reloaded_b.panes[0].id.as_str()),
        (Some(19), "pane-b")
    );
    assert_eq!(fs::read_to_string(&global_path).unwrap(), protected_global);
    assert_eq!(fs::read_to_string(&path_a).unwrap(), corrupt_a);

    // Valid global session for B recovers corrupted local sessions/B.toml before switching to C.
    let mut valid_b = SessionState::for_workspace(&cfg, &ws_b);
    valid_b.font_size = Some(22);
    valid_b
        .panes
        .push(make_pane("pane-b-valid", &ws_b.root_path));
    write_toml_atomic(&global_path, &valid_b).unwrap();
    let path_b = workspace_session_path(&dir, &ws_b.name, &ws_b.root_path);
    fs::write(&path_b, "corrupt local b = [").unwrap();
    let recovered = load_or_create_session_with_state_in(&dir, &cfg).unwrap();
    assert_eq!(recovered.session.panes[0].id, "pane-b-valid");
    assert_eq!(recovered.session.font_size, Some(22));
    assert!(!recovered.global_session_protected);
    assert!(recovered.recovery_workspaces.is_empty());
    assert_eq!(
        load_workspace_session_in(&dir, &cfg, &ws_b).unwrap().panes[0].id,
        "pane-b-valid"
    );

    #[cfg(unix)]
    {
        // Migration failure (sessions/B.toml missing & sessions dir read-only) protects global
        // session.toml until B's local file can be written, then controlled recovery lifts protection.
        use std::os::unix::fs::PermissionsExt;
        fs::remove_file(&path_b).unwrap();
        let sessions_dir = path_b.parent().unwrap();
        fs::set_permissions(sessions_dir, fs::Permissions::from_mode(0o555)).unwrap();
        let mig_fail = load_or_create_session_with_state_in(&dir, &cfg).unwrap();
        fs::set_permissions(sessions_dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(mig_fail.global_session_protected);
        assert_eq!(mig_fail.session.panes[0].id, "pane-b-valid");
        let sess_c = SessionState::for_workspace(&cfg, &ws_cfg("Gamma", "/tmp/gamma"));
        save_session_with_policy_in(&dir, &sess_c, false, mig_fail.global_session_protected)
            .unwrap();
        assert!(!try_recover_global_session_in(&dir, &sess_c).unwrap());
        // Save B locally, then global recovery succeeds cleanly.
        save_workspace_session_guarded_in(&dir, &mig_fail.session, false).unwrap();
        assert!(try_recover_global_session_in(&dir, &sess_c).unwrap());
    }

    fs::remove_dir_all(&dir).unwrap();
}
