use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{SESSION_FILE_NAME, SESSIONS_DIR_NAME, validate_session, write_toml_atomic};
use crate::config_types::{
    AppConfig, SessionState, WorkspaceProfileConfig, unique_backup_path, workspace_session_slug,
};
use crate::error::AppError;

pub(crate) fn workspace_session_path(dir: &Path, name: &str, root_path: &str) -> PathBuf {
    let slug = workspace_session_slug(name, root_path);
    dir.join(SESSIONS_DIR_NAME).join(format!("{slug}.toml"))
}

pub(crate) fn load_or_create_session_in(
    dir: &Path,
    config: &AppConfig,
) -> Result<SessionState, AppError> {
    let legacy_path = dir.join(SESSION_FILE_NAME);
    let default_ws_path = workspace_session_path(dir, &config.profile_name, &config.workspace_root);
    if !legacy_path.exists() {
        if default_ws_path.exists() {
            let existing = read_session_file(&default_ws_path)?;
            if let Err(err) = write_toml_atomic(&legacy_path, &existing) {
                tracing::warn!(
                    error = %err,
                    "restored workspace session but failed to refresh session.toml"
                );
            }
            return Ok(existing);
        }
        let initial = SessionState::from_config(config);
        save_session_in(dir, &initial)?;
        return Ok(initial);
    }
    match read_session_file(&legacy_path) {
        Ok(legacy) => {
            let ws_path =
                workspace_session_path(dir, &legacy.active_workspace, &legacy.workspace_root);
            if ws_path.exists() {
                return read_session_file(&ws_path);
            }
            if let Err(err) = write_toml_atomic(&ws_path, &legacy) {
                tracing::warn!(
                    error = %err,
                    "failed to migrate legacy session to per-workspace file"
                );
            }
            Ok(legacy)
        }
        Err(legacy_err) => {
            if default_ws_path.exists() {
                let existing = read_session_file(&default_ws_path)?;
                let bak = unique_backup_path(dir, SESSION_FILE_NAME);
                match fs::copy(&legacy_path, &bak) {
                    Ok(_) => {
                        if let Err(err) = write_toml_atomic(&legacy_path, &existing) {
                            tracing::warn!(
                                error = %err,
                                "recovered workspace session but failed to refresh session.toml"
                            );
                        }
                    }
                    Err(err) => {
                        tracing::warn!(
                            error = %err,
                            "failed to back up corrupt session.toml; leaving original file untouched"
                        );
                    }
                }
                return Ok(existing);
            }
            Err(legacy_err)
        }
    }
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

pub(crate) fn save_session_guarded_in(
    dir: &Path,
    session: &SessionState,
    in_recovery: bool,
) -> Result<(), AppError> {
    if in_recovery {
        return Err(AppError::Validation(
            "session is in recovery mode; autosave blocked to preserve existing session file"
                .to_string(),
        ));
    }
    save_session_in(dir, session)
}

pub(crate) fn save_workspace_session_guarded_in(
    dir: &Path,
    session: &SessionState,
    in_recovery: bool,
) -> Result<(), AppError> {
    if in_recovery {
        return Err(AppError::Validation(
            "workspace session is in recovery mode; overwrite blocked to preserve existing file"
                .to_string(),
        ));
    }
    validate_session(session)?;
    let ws_path = workspace_session_path(dir, &session.active_workspace, &session.workspace_root);
    write_toml_atomic(&ws_path, session)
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
