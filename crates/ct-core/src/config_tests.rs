use super::*;
use crate::config_types::{
    SavedPaneState, SavedTerminalGroupState, SavedTerminalTabState, SavedTerminalViewState,
};

fn sample_pane(id: &str, title: &str, cwd: &str, ratio: f64) -> SavedPaneState {
    SavedPaneState {
        id: id.to_string(),
        title: title.to_string(),
        icon: "terminal".to_string(),
        watermark: "none".to_string(),
        cwd: cwd.to_string(),
        startup_cmd: None,
        ratio,
    }
}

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
fn config_and_session_roundtrip_atomically() {
    let dir = unique_temp_dir("roundtrip");
    let mut config = load_or_create_config_in(&dir).unwrap();
    assert_eq!(config.shortcuts.focus_prev_pane, "Ctrl+Shift+Left");

    config.font_size = 15;
    config.shortcuts.new_pane = "Ctrl+Shift+N".to_string();
    write_toml_atomic(&dir.join(CONFIG_FILE_NAME), &config).unwrap();
    let reloaded_cfg = load_or_create_config_in(&dir).unwrap();
    assert_eq!(reloaded_cfg, config);

    let mut session = load_or_create_session_in(&dir, &reloaded_cfg).unwrap();
    assert!(session.panes.is_empty());
    session.layout_preset = "main-stack".to_string();
    session
        .panes
        .push(sample_pane("pane-1", "Agent A", "/tmp", 31.5));
    save_session_in(&dir, &session).unwrap();
    let reloaded_sess = load_or_create_session_in(&dir, &reloaded_cfg).unwrap();
    assert_eq!(reloaded_sess, session);

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn corrupt_config_returns_error_without_overwriting() {
    let dir = unique_temp_dir("corrupt");
    let path = dir.join(CONFIG_FILE_NAME);
    fs::write(&path, "not valid = [ toml").unwrap();
    let err = load_or_create_config_in(&dir).unwrap_err();
    assert!(matches!(err, AppError::Config(_)));
    assert_eq!(fs::read_to_string(&path).unwrap(), "not valid = [ toml");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn loads_legacy_config_and_session_and_auto_migrates() {
    let dir = unique_temp_dir("legacy");
    fs::write(
        dir.join(CONFIG_FILE_NAME),
        r#"
profileName = "Cong Thang IT"
appTitle = "CONG THANG IT"
workspaceRoot = "/tmp/ws-legacy"
fontSize = 13
forceDomRenderer = false

[[workspaces]]
name = "Cong Thang IT"
rootPath = "/tmp/ws-legacy"

[shortcuts]
new_pane = "Ctrl+Shift+T"
"#,
    )
    .unwrap();
    fs::write(
        dir.join(SESSION_FILE_NAME),
        r#"
activeWorkspace = "Cong Thang IT"
workspaceRoot = "/tmp/ws-legacy"
layoutPreset = "columns"
mainSplitRatio = 47.5
focusedPaneId = "pane-13"
fontSize = 13
theme = "nord"

[[panes]]
id = "pane-13"
title = "Antigravity CLI"
icon = "sparkles"
watermark = "none"
cwd = "/tmp/ws-legacy"
startupCmd = "agy"
ratio = 100.0
"#,
    )
    .unwrap();

    let cfg = load_or_create_config_in(&dir).unwrap();
    assert_eq!(cfg.shortcuts.zoom_in, "Ctrl+=");
    assert_eq!(cfg.ui_scale_percent, 100);
    let sess = load_or_create_session_in(&dir, &cfg).unwrap();
    assert_eq!(sess.panes[0].title, "Antigravity CLI");
    assert_eq!(sess.panes[0].startup_cmd.as_deref(), Some("agy"));
    assert!(sess.terminal.is_none());

    let migrated = workspace_session_path(&dir, "Cong Thang IT", "/tmp/ws-legacy");
    assert!(migrated.exists(), "legacy session should auto-migrate");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn per_workspace_sessions_and_terminal_tabs_are_isolated() {
    let dir = unique_temp_dir("per-ws");
    let cfg = load_or_create_config_in(&dir).unwrap();
    let ws_a = WorkspaceProfileConfig {
        name: "Alpha".to_string(),
        root_path: "/tmp/alpha".to_string(),
    };
    let ws_b = WorkspaceProfileConfig {
        name: "Beta".to_string(),
        root_path: "/tmp/beta".to_string(),
    };

    let mut sess_a = load_workspace_session_in(&dir, &cfg, &ws_a).unwrap();
    assert!(sess_a.panes.is_empty());
    sess_a
        .panes
        .push(sample_pane("pane-1", "Alpha Claude", "/tmp/alpha", 100.0));
    sess_a.terminal = Some(SavedTerminalViewState {
        layout_preset: "grid-2x2".to_string(),
        main_split_ratio: 62.0,
        focused_group_id: "tgroup-2".to_string(),
        groups: vec![SavedTerminalGroupState {
            id: "tgroup-1".to_string(),
            active_tab_id: "term-tab-2".to_string(),
            ratio: 50.0,
            tabs: vec![
                SavedTerminalTabState {
                    id: "term-tab-1".to_string(),
                    title: "cargo".to_string(),
                    cwd: "/tmp/alpha/src".to_string(),
                },
                SavedTerminalTabState {
                    id: "term-tab-2".to_string(),
                    title: "logs".to_string(),
                    cwd: "/tmp/alpha".to_string(),
                },
            ],
        }],
    });
    save_session_in(&dir, &sess_a).unwrap();

    let mut sess_b = load_workspace_session_in(&dir, &cfg, &ws_b).unwrap();
    assert_eq!(sess_b.workspace_root, "/tmp/beta");
    sess_b
        .panes
        .push(sample_pane("pane-1", "Beta Shell", "/tmp/beta", 100.0));
    save_session_in(&dir, &sess_b).unwrap();

    // Switching back to Alpha must restore Alpha's exact panes & 4 · Terminal state.
    let restored_a = load_workspace_session_in(&dir, &cfg, &ws_a).unwrap();
    assert_eq!(restored_a.panes[0].title, "Alpha Claude");
    let term = restored_a.terminal.unwrap();
    assert_eq!(term.layout_preset, "grid-2x2");
    assert_eq!(term.groups[0].tabs.len(), 2);
    assert_eq!(term.groups[0].tabs[0].cwd, "/tmp/alpha/src");

    // Relaunching after Beta was last saved resumes Beta while keeping Alpha intact.
    let resumed_boot = load_or_create_session_in(&dir, &cfg).unwrap();
    assert_eq!(resumed_boot.active_workspace, "Beta");
    assert_eq!(resumed_boot.panes[0].title, "Beta Shell");

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn resolves_existing_custom_avatar_path_and_ignores_missing() {
    let dir = unique_temp_dir("avatar");
    let img = dir.join("me.png");
    fs::write(&img, b"png").unwrap();

    let found = resolve_avatar_path(Some(img.to_str().unwrap()));
    assert_eq!(found, Some(img));
    assert_eq!(resolve_avatar_path(Some("/nonexistent/avatar.png")), None);
    assert_eq!(resolve_avatar_path(Some("   ")), None);
    assert_eq!(resolve_avatar_path(None), None);

    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn validate_config_rejects_invalid_fields_and_shortcut_conflicts() {
    let mut cfg = AppConfig::default();
    assert!(validate_config(&cfg).is_ok());

    cfg.profile_name = "   ".to_string();
    assert!(validate_config(&cfg).is_err());

    cfg = AppConfig::default();
    cfg.font_size = 64;
    assert!(validate_config(&cfg).is_err());

    cfg = AppConfig::default();
    cfg.ui_scale_percent = 70;
    assert!(validate_config(&cfg).is_err());

    cfg = AppConfig::default();
    cfg.ui_scale_percent = 160;
    assert!(validate_config(&cfg).is_err());

    cfg = AppConfig::default();
    cfg.avatar_path = Some("/nonexistent/avatar-xyz.png".to_string());
    assert!(validate_config(&cfg).is_err());

    cfg = AppConfig::default();
    cfg.workspaces.clear();
    assert!(validate_config(&cfg).is_err());

    cfg = AppConfig::default();
    cfg.shortcuts.close_pane = cfg.shortcuts.new_pane.clone();
    assert!(validate_config(&cfg).is_err());
}

#[test]
fn empty_home_panes_session_roundtrips() {
    let dir = unique_temp_dir("empty-panes");
    let cfg = load_or_create_config_in(&dir).unwrap();
    let mut sess = load_or_create_session_in(&dir, &cfg).unwrap();
    sess.panes.clear();
    sess.focused_pane_id.clear();
    save_session_in(&dir, &sess).unwrap();

    let reloaded = load_or_create_session_in(&dir, &cfg).unwrap();
    assert!(reloaded.panes.is_empty());
    assert!(reloaded.focused_pane_id.is_empty());
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn legacy_config_keeps_user_ctrl_shift_p_without_falling_back() {
    let dir = unique_temp_dir("legacy-shortcut-conflict");
    fs::write(
        dir.join(CONFIG_FILE_NAME),
        r#"
profileName = "Custom User"
appTitle = "CUSTOM"
workspaceRoot = "/tmp/custom-ws"
fontSize = 15
theme = "nord"
forceDomRenderer = false

[[workspaces]]
name = "Custom User"
rootPath = "/tmp/custom-ws"

[shortcuts]
new_pane = "Ctrl+Shift+P"
view_1 = "Alt+9"
view_9 = "Alt+1"
"#,
    )
    .unwrap();

    let cfg = load_or_create_config_in(&dir).unwrap();
    assert_eq!(cfg.profile_name, "Custom User");
    assert_eq!(cfg.font_size, 15);
    assert_eq!(cfg.context_session_auto_clean_days, 3);
    assert_eq!(cfg.shortcuts.new_pane, "Ctrl+Shift+P");
    assert_eq!(cfg.shortcuts.view_1, "Alt+9");
    assert!(cfg.shortcuts.command_palette.is_empty());

    fs::remove_dir_all(&dir).unwrap();
}
