use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

pub use crate::config_types::{AppConfig, SessionState};
use crate::error::AppError;

const CONFIG_DIR_NAME: &str = "ct-terminal";
const CONFIG_FILE_NAME: &str = "config.toml";
const SESSION_FILE_NAME: &str = "session.toml";
const MIN_FONT_SIZE: u16 = 8;
const MAX_FONT_SIZE: u16 = 48;

pub fn load_or_create_config() -> Result<AppConfig, AppError> {
    let dir = resolve_config_dir()?;
    load_or_create_config_in(&dir)
}

pub fn save_config(config: &AppConfig) -> Result<(), AppError> {
    validate_config(config)?;
    let dir = resolve_config_dir()?;
    write_toml_atomic(&dir.join(CONFIG_FILE_NAME), config)
}

pub fn load_or_create_session(config: &AppConfig) -> Result<SessionState, AppError> {
    let dir = resolve_config_dir()?;
    load_or_create_session_in(&dir, config)
}

pub fn save_session(session: &SessionState) -> Result<(), AppError> {
    validate_session(session)?;
    let dir = resolve_config_dir()?;
    write_toml_atomic(&dir.join(SESSION_FILE_NAME), session)
}

pub(crate) fn load_or_create_config_in(dir: &Path) -> Result<AppConfig, AppError> {
    let path = dir.join(CONFIG_FILE_NAME);
    if !path.exists() {
        let defaults = AppConfig::default();
        write_toml_atomic(&path, &defaults)?;
        return Ok(defaults);
    }
    let raw = fs::read_to_string(&path)
        .map_err(|err| AppError::Config(format!("failed to read {}: {err}", path.display())))?;
    let config: AppConfig = toml::from_str(&raw)
        .map_err(|err| AppError::Config(format!("invalid TOML in {}: {err}", path.display())))?;
    validate_config(&config)?;
    Ok(config)
}

pub(crate) fn load_or_create_session_in(
    dir: &Path,
    config: &AppConfig,
) -> Result<SessionState, AppError> {
    let path = dir.join(SESSION_FILE_NAME);
    if !path.exists() {
        let initial = SessionState::from_config(config);
        write_toml_atomic(&path, &initial)?;
        return Ok(initial);
    }
    let raw = fs::read_to_string(&path)
        .map_err(|err| AppError::Config(format!("failed to read {}: {err}", path.display())))?;
    let session: SessionState = toml::from_str(&raw)
        .map_err(|err| AppError::Config(format!("invalid TOML in {}: {err}", path.display())))?;
    validate_session(&session)?;
    Ok(session)
}

pub(crate) fn write_toml_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            AppError::Config(format!("failed to create {}: {err}", parent.display()))
        })?;
    }
    let serialized = toml::to_string_pretty(value)
        .map_err(|err| AppError::Config(format!("failed to serialize TOML: {err}")))?;
    let tmp_path = path.with_extension("toml.tmp");
    let mut file = File::create(&tmp_path).map_err(|err| {
        AppError::Config(format!("failed to create {}: {err}", tmp_path.display()))
    })?;
    file.write_all(serialized.as_bytes()).map_err(|err| {
        AppError::Config(format!("failed to write {}: {err}", tmp_path.display()))
    })?;
    file.sync_all()
        .map_err(|err| AppError::Config(format!("failed to sync {}: {err}", tmp_path.display())))?;
    fs::rename(&tmp_path, path)
        .map_err(|err| AppError::Config(format!("failed to rename {}: {err}", path.display())))
}

fn validate_config(config: &AppConfig) -> Result<(), AppError> {
    if !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&config.font_size) {
        return Err(AppError::Validation(format!(
            "font_size {} must be between {MIN_FONT_SIZE} and {MAX_FONT_SIZE}",
            config.font_size
        )));
    }
    Ok(())
}

fn validate_session(session: &SessionState) -> Result<(), AppError> {
    if session.panes.is_empty() {
        return Err(AppError::Validation(
            "session must contain at least one pane".to_string(),
        ));
    }
    let valid_presets = ["columns", "grid-2x2", "main-stack", "single"];
    if !valid_presets.contains(&session.layout_preset.as_str()) {
        return Err(AppError::Validation(format!(
            "unsupported layout preset: {}",
            session.layout_preset
        )));
    }
    Ok(())
}

pub(crate) fn resolve_config_dir() -> Result<PathBuf, AppError> {
    dirs::config_dir()
        .map(|base| base.join(CONFIG_DIR_NAME))
        .ok_or_else(|| AppError::Config("unable to resolve user config directory".to_string()))
}

#[cfg(test)]
mod tests {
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
    fn config_and_session_roundtrip_atomically() {
        let dir = unique_temp_dir("roundtrip");
        let mut config = load_or_create_config_in(&dir).unwrap();
        assert_eq!(config.default_panes.len(), 1);
        assert_eq!(config.shortcuts.focus_prev_pane, "Ctrl+Shift+Left");

        config.font_size = 15;
        config.shortcuts.new_pane = "Ctrl+Shift+N".to_string();
        write_toml_atomic(&dir.join(CONFIG_FILE_NAME), &config).unwrap();
        let reloaded_cfg = load_or_create_config_in(&dir).unwrap();
        assert_eq!(reloaded_cfg, config);

        let mut session = load_or_create_session_in(&dir, &reloaded_cfg).unwrap();
        session.layout_preset = "main-stack".to_string();
        session.panes[0].title = "Agent A".to_string();
        session.panes[0].ratio = 31.5;
        write_toml_atomic(&dir.join(SESSION_FILE_NAME), &session).unwrap();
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
}
