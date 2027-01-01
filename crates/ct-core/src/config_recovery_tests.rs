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
    assert_eq!(cfg.shortcuts.new_pane, "Ctrl+Shift+P");
    assert_eq!(cfg.shortcuts.view_1, "Alt+9");
    assert!(cfg.shortcuts.command_palette.is_empty());

    fs::remove_dir_all(&dir).unwrap();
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
    fallback.workspaces.push(WorkspaceProfileConfig {
        name: "Added".to_string(),
        root_path: "/tmp/added".to_string(),
    });
    // Unconfirmed write (e.g. Add Workspace or unconfirmed Save) must fail and preserve disk file.
    assert!(save_config_guarded_in(&dir, &fallback, true, false).is_err());
    assert_eq!(fs::read_to_string(&cfg_path).unwrap(), broken_toml);
    assert!(!dir.join("config.toml.bak").exists());

    // Confirmed overwrite backs up original config.toml before atomic save.
    let bak = save_config_guarded_in(&dir, &fallback, true, true)
        .unwrap()
        .expect("backup path should be created");
    assert_eq!(fs::read_to_string(&bak).unwrap(), broken_toml);
    let reloaded = load_or_create_config_in(&dir).unwrap();
    assert_eq!(reloaded.workspaces.len(), fallback.workspaces.len());

    fs::remove_dir_all(&dir).unwrap();
}
