use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::config_types::unique_backup_path;
pub use crate::config_types::{
    AppConfig, SessionState, WorkspaceProfileConfig, workspace_session_slug,
};
use crate::error::AppError;
use crate::shortcuts::{find_shortcut_conflicts, unbind_conflicting_omitted_defaults};

const CONFIG_DIR_NAME: &str = "ct-terminal";
const CONFIG_FILE_NAME: &str = "config.toml";
const SESSION_FILE_NAME: &str = "session.toml";
const SESSIONS_DIR_NAME: &str = "sessions";
const MIN_FONT_SIZE: u16 = 8;
const MAX_FONT_SIZE: u16 = 48;
const MIN_UI_SCALE_PERCENT: u16 = 80;
const MAX_UI_SCALE_PERCENT: u16 = 150;

pub fn load_or_create_config() -> Result<AppConfig, AppError> {
    let dir = resolve_config_dir()?;
    load_or_create_config_in(&dir)
}

pub fn save_config(config: &AppConfig) -> Result<(), AppError> {
    save_config_guarded(config, false, false).map(|_| ())
}

pub fn save_config_guarded(
    config: &AppConfig,
    in_recovery: bool,
    confirmed_overwrite: bool,
) -> Result<Option<PathBuf>, AppError> {
    let dir = resolve_config_dir()?;
    save_config_guarded_in(&dir, config, in_recovery, confirmed_overwrite)
}

pub(crate) fn save_config_guarded_in(
    dir: &Path,
    config: &AppConfig,
    in_recovery: bool,
    confirmed_overwrite: bool,
) -> Result<Option<PathBuf>, AppError> {
    validate_config(config)?;
    if in_recovery && !confirmed_overwrite {
        return Err(AppError::Validation(
            "config.toml is in recovery mode; explicit overwrite confirmation is required"
                .to_string(),
        ));
    }
    let path = dir.join(CONFIG_FILE_NAME);
    let backup_path = if in_recovery && path.exists() {
        let bak = unique_backup_path(dir, CONFIG_FILE_NAME);
        fs::copy(&path, &bak).map_err(|err| {
            AppError::Config(format!(
                "failed to back up {} to {}: {err}",
                path.display(),
                bak.display()
            ))
        })?;
        Some(bak)
    } else {
        None
    };
    write_toml_atomic(&path, config)?;
    Ok(backup_path)
}

pub fn load_or_create_session(config: &AppConfig) -> Result<SessionState, AppError> {
    let dir = resolve_config_dir()?;
    load_or_create_session_in(&dir, config)
}

pub fn load_workspace_session(
    config: &AppConfig,
    workspace: &WorkspaceProfileConfig,
) -> Result<SessionState, AppError> {
    let dir = resolve_config_dir()?;
    load_workspace_session_in(&dir, config, workspace)
}

pub fn save_session(session: &SessionState) -> Result<(), AppError> {
    validate_session(session)?;
    let dir = resolve_config_dir()?;
    save_session_in(&dir, session)
}

pub fn save_workspace_session_only(session: &SessionState) -> Result<(), AppError> {
    validate_session(session)?;
    let dir = resolve_config_dir()?;
    let ws_path = workspace_session_path(&dir, &session.active_workspace, &session.workspace_root);
    write_toml_atomic(&ws_path, session)
}

pub fn resolve_avatar_path(raw: Option<&str>) -> Option<PathBuf> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let expanded = if let Some(rest) = trimmed.strip_prefix("~/") {
        dirs::home_dir()?.join(rest)
    } else {
        PathBuf::from(trimmed)
    };
    expanded.is_file().then_some(expanded)
}

fn workspace_session_path(dir: &Path, name: &str, root_path: &str) -> PathBuf {
    let slug = workspace_session_slug(name, root_path);
    dir.join(SESSIONS_DIR_NAME).join(format!("{slug}.toml"))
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
    let mut config: AppConfig = toml::from_str(&raw)
        .map_err(|err| AppError::Config(format!("invalid TOML in {}: {err}", path.display())))?;
    unbind_conflicting_omitted_defaults(&raw, &mut config.shortcuts);
    validate_config(&config)?;
    Ok(config)
}

pub(crate) fn load_or_create_session_in(
    dir: &Path,
    config: &AppConfig,
) -> Result<SessionState, AppError> {
    let legacy_path = dir.join(SESSION_FILE_NAME);
    if !legacy_path.exists() {
        let ws_path = workspace_session_path(dir, &config.profile_name, &config.workspace_root);
        if ws_path.exists() {
            let existing = read_session_file(&ws_path)?;
            write_toml_atomic(&legacy_path, &existing)?;
            return Ok(existing);
        }
        let initial = SessionState::from_config(config);
        save_session_in(dir, &initial)?;
        return Ok(initial);
    }
    let legacy = read_session_file(&legacy_path)?;
    let ws_path = workspace_session_path(dir, &legacy.active_workspace, &legacy.workspace_root);
    if ws_path.exists() {
        return read_session_file(&ws_path);
    }
    // Auto-migrate legacy global session.toml into per-workspace session storage.
    write_toml_atomic(&ws_path, &legacy)?;
    Ok(legacy)
}

pub(crate) fn load_workspace_session_in(
    dir: &Path,
    config: &AppConfig,
    workspace: &WorkspaceProfileConfig,
) -> Result<SessionState, AppError> {
    let ws_path = workspace_session_path(dir, &workspace.name, &workspace.root_path);
    if ws_path.exists() {
        return read_session_file(&ws_path);
    }
    let legacy_path = dir.join(SESSION_FILE_NAME);
    if legacy_path.exists()
        && let Ok(legacy) = read_session_file(&legacy_path)
        && legacy.active_workspace == workspace.name
        && legacy.workspace_root == workspace.root_path
    {
        write_toml_atomic(&ws_path, &legacy)?;
        return Ok(legacy);
    }
    let fresh = SessionState::for_workspace(config, workspace);
    write_toml_atomic(&ws_path, &fresh)?;
    Ok(fresh)
}

pub(crate) fn save_session_in(dir: &Path, session: &SessionState) -> Result<(), AppError> {
    validate_session(session)?;
    let ws_path = workspace_session_path(dir, &session.active_workspace, &session.workspace_root);
    write_toml_atomic(&ws_path, session)?;
    write_toml_atomic(&dir.join(SESSION_FILE_NAME), session)
}

fn read_session_file(path: &Path) -> Result<SessionState, AppError> {
    let raw = fs::read_to_string(path)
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

pub fn validate_config(config: &AppConfig) -> Result<(), AppError> {
    if config.profile_name.trim().is_empty() {
        return Err(AppError::Validation(
            "profile name cannot be empty".to_string(),
        ));
    }
    if !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&config.font_size) {
        return Err(AppError::Validation(format!(
            "font_size {} must be between {MIN_FONT_SIZE} and {MAX_FONT_SIZE}",
            config.font_size
        )));
    }
    if !(MIN_UI_SCALE_PERCENT..=MAX_UI_SCALE_PERCENT).contains(&config.ui_scale_percent) {
        return Err(AppError::Validation(format!(
            "ui_scale_percent {} must be between {MIN_UI_SCALE_PERCENT} and {MAX_UI_SCALE_PERCENT}",
            config.ui_scale_percent
        )));
    }
    if let Some(raw_avatar) = config.avatar_path.as_deref()
        && !raw_avatar.trim().is_empty()
        && resolve_avatar_path(Some(raw_avatar)).is_none()
    {
        return Err(AppError::Validation(format!(
            "avatar file not found: {}",
            raw_avatar.trim()
        )));
    }
    if config.workspaces.is_empty() {
        return Err(AppError::Validation(
            "at least one workspace must be configured".to_string(),
        ));
    }
    for ws in &config.workspaces {
        if ws.name.trim().is_empty() || ws.root_path.trim().is_empty() {
            return Err(AppError::Validation(
                "workspace name and root path cannot be empty".to_string(),
            ));
        }
    }
    let conflicts = find_shortcut_conflicts(&config.shortcuts);
    if let Some((a, b, combo)) = conflicts.first() {
        return Err(AppError::Validation(format!(
            "shortcut conflict: '{a}' and '{b}' both use {combo}"
        )));
    }
    Ok(())
}

fn validate_session(session: &SessionState) -> Result<(), AppError> {
    let valid_presets = ["columns", "grid-2x2", "main-stack", "single"];
    if !valid_presets.contains(&session.layout_preset.as_str()) {
        return Err(AppError::Validation(format!(
            "unsupported layout preset: {}",
            session.layout_preset
        )));
    }
    if let Some(term) = &session.terminal
        && !valid_presets.contains(&term.layout_preset.as_str())
    {
        return Err(AppError::Validation(format!(
            "unsupported terminal layout preset: {}",
            term.layout_preset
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
#[path = "config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "config_recovery_tests.rs"]
mod recovery_tests;
