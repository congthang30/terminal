use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

use crate::config_types::unique_backup_path;
pub use crate::config_types::{
    AppConfig, SessionState, WorkspaceProfileConfig, workspace_session_slug,
};
use crate::error::AppError;
use crate::shortcuts::{find_shortcut_conflicts, unbind_conflicting_omitted_defaults};

#[path = "config_session.rs"]
mod session;

pub use session::SessionLoadOutcome;
#[cfg(test)]
pub(crate) use session::{load_or_create_session_in, save_session_in, workspace_session_path};
pub(crate) use session::{
    load_or_create_session_with_state_in, load_workspace_session_in,
    read_existing_workspace_session_in, save_session_with_policy_in,
    save_workspace_session_guarded_in, save_workspace_session_with_backup_in,
    try_recover_global_session_in,
};

const CONFIG_DIR_NAME: &str = "ct-terminal";
const CONFIG_FILE_NAME: &str = "config.toml";
pub(crate) const SESSION_FILE_NAME: &str = "session.toml";
pub(crate) const SESSIONS_DIR_NAME: &str = "sessions";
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
            AppError::Config(format!("failed to back up {}: {err}", path.display()))
        })?;
        Some(bak)
    } else {
        None
    };
    write_toml_atomic(&path, config)?;
    Ok(backup_path)
}

pub fn load_or_create_session(config: &AppConfig) -> Result<SessionState, AppError> {
    load_or_create_session_with_state(config).map(|o| o.session)
}

pub fn load_or_create_session_with_state(
    config: &AppConfig,
) -> Result<SessionLoadOutcome, AppError> {
    load_or_create_session_with_state_in(&resolve_config_dir()?, config)
}

pub fn read_existing_workspace_session(
    workspace: &WorkspaceProfileConfig,
) -> Result<Option<SessionState>, AppError> {
    read_existing_workspace_session_in(&resolve_config_dir()?, workspace)
}

pub fn load_workspace_session(
    config: &AppConfig,
    workspace: &WorkspaceProfileConfig,
) -> Result<SessionState, AppError> {
    load_workspace_session_in(&resolve_config_dir()?, config, workspace)
}

pub fn save_session(session: &SessionState) -> Result<(), AppError> {
    save_session_with_policy(session, false, false)
}

pub fn save_session_with_policy(
    session: &SessionState,
    ws_in_recovery: bool,
    global_protected: bool,
) -> Result<(), AppError> {
    save_session_with_policy_in(
        &resolve_config_dir()?,
        session,
        ws_in_recovery,
        global_protected,
    )
}

pub fn try_recover_global_session(session: &SessionState) -> Result<bool, AppError> {
    try_recover_global_session_in(&resolve_config_dir()?, session)
}

pub fn save_workspace_session_only(session: &SessionState) -> Result<(), AppError> {
    save_workspace_session_guarded(session, false)
}

pub fn save_workspace_session_with_backup(
    session: &SessionState,
) -> Result<Option<PathBuf>, AppError> {
    save_workspace_session_with_backup_in(&resolve_config_dir()?, session)
}

pub fn save_workspace_session_guarded(
    session: &SessionState,
    in_recovery: bool,
) -> Result<(), AppError> {
    save_workspace_session_guarded_in(&resolve_config_dir()?, session, in_recovery)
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

static ATOMIC_TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn unique_atomic_tmp_path(path: &Path) -> PathBuf {
    let seq = ATOMIC_TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file.toml".to_string());
    path.with_file_name(format!(".{name}.{pid}.{seq}.tmp"))
}

pub(crate) fn write_toml_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), AppError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| {
            AppError::Config(format!("failed to create {}: {err}", parent.display()))
        })?;
    }
    let serialized = toml::to_string_pretty(value)
        .map_err(|err| AppError::Config(format!("failed to serialize TOML: {err}")))?;
    let tmp_path = unique_atomic_tmp_path(path);
    let write_res = (|| -> Result<(), AppError> {
        let mut file = File::create(&tmp_path).map_err(|err| {
            AppError::Config(format!("failed to create {}: {err}", tmp_path.display()))
        })?;
        file.write_all(serialized.as_bytes()).map_err(|err| {
            AppError::Config(format!("failed to write {}: {err}", tmp_path.display()))
        })?;
        file.sync_all().map_err(|err| {
            AppError::Config(format!("failed to sync {}: {err}", tmp_path.display()))
        })?;
        fs::rename(&tmp_path, path)
            .map_err(|err| AppError::Config(format!("failed to rename {}: {err}", path.display())))
    })();
    if write_res.is_err()
        && let Err(rm_err) = fs::remove_file(&tmp_path)
    {
        tracing::debug!(error = %rm_err, path = %tmp_path.display(), "failed to clean temp file");
    }
    write_res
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

pub(crate) fn validate_session(session: &SessionState) -> Result<(), AppError> {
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

#[cfg(test)]
#[path = "config_session_tests.rs"]
mod session_tests;
