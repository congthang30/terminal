use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{SESSION_FILE_NAME, SESSIONS_DIR_NAME, validate_session, write_toml_atomic};
use crate::config_types::{
    AppConfig, SessionState, WorkspaceProfileConfig, unique_backup_path, workspace_session_slug,
};
use crate::error::AppError;

#[derive(Debug, Clone)]
pub struct SessionLoadOutcome {
    pub session: SessionState,
    pub global_session_protected: bool,
    pub recovery_workspaces: Vec<String>,
    pub warning: Option<String>,
}

pub(crate) fn workspace_session_path(dir: &Path, name: &str, root_path: &str) -> PathBuf {
    let slug = workspace_session_slug(name, root_path);
    dir.join(SESSIONS_DIR_NAME).join(format!("{slug}.toml"))
}

pub(crate) fn load_or_create_session_with_state_in(
    dir: &Path,
    config: &AppConfig,
) -> Result<SessionLoadOutcome, AppError> {
    let legacy_path = dir.join(SESSION_FILE_NAME);
    let default_ws_path = workspace_session_path(dir, &config.profile_name, &config.workspace_root);
    if !legacy_path.exists() {
        if default_ws_path.exists() {
            let (name, root) = (&config.profile_name, &config.workspace_root);
            let existing = read_workspace_session_file(&default_ws_path, name, root)?;
            if let Err(err) = write_toml_atomic(&legacy_path, &existing) {
                tracing::warn!(error = %err, "failed to refresh session.toml after restore");
            }
            return Ok(healthy_outcome(existing));
        }
        let initial = SessionState::from_config(config);
        save_session_in(dir, &initial)?;
        return Ok(healthy_outcome(initial));
    }
    match read_session_file(&legacy_path) {
        Ok(legacy) => recover_from_valid_global(dir, &legacy_path, legacy),
        Err(err) => recover_from_corrupt_global(dir, &legacy_path, &default_ws_path, config, err),
    }
}

fn recover_from_valid_global(
    dir: &Path,
    _legacy_path: &Path,
    legacy: SessionState,
) -> Result<SessionLoadOutcome, AppError> {
    let slug = workspace_session_slug(&legacy.active_workspace, &legacy.workspace_root);
    let ws_path = workspace_session_path(dir, &legacy.active_workspace, &legacy.workspace_root);
    if !ws_path.exists() {
        if let Err(err) = write_toml_atomic(&ws_path, &legacy) {
            tracing::warn!(
                error = %err,
                "failed to migrate legacy session to per-workspace file; protecting session.toml"
            );
            return Ok(SessionLoadOutcome {
                session: legacy,
                global_session_protected: true,
                recovery_workspaces: Vec::new(),
                warning: Some(format!(
                    "Could not create workspace session file ({err}); session.toml write-protected."
                )),
            });
        }
        return Ok(healthy_outcome(legacy));
    }
    match read_workspace_session_file(&ws_path, &legacy.active_workspace, &legacy.workspace_root) {
        Ok(ws) => Ok(healthy_outcome(ws)),
        Err(ws_err) => {
            let ws_name = ws_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| format!("{slug}.toml"));
            let bak = unique_backup_path(ws_path.parent().unwrap_or(dir), &ws_name);
            match fs::copy(&ws_path, &bak) {
                Ok(_) if write_toml_atomic(&ws_path, &legacy).is_ok() => Ok(SessionLoadOutcome {
                    session: legacy,
                    global_session_protected: false,
                    recovery_workspaces: Vec::new(),
                    warning: Some(format!(
                        "Recovered corrupted workspace session from session.toml ({ws_err})."
                    )),
                }),
                _ => Ok(SessionLoadOutcome {
                    session: legacy,
                    global_session_protected: true,
                    recovery_workspaces: vec![slug],
                    warning: Some(format!(
                        "Workspace session corrupted ({ws_err}); using session.toml in RAM with writes protected."
                    )),
                }),
            }
        }
    }
}

fn recover_from_corrupt_global(
    dir: &Path,
    legacy_path: &Path,
    default_ws_path: &Path,
    config: &AppConfig,
    legacy_err: AppError,
) -> Result<SessionLoadOutcome, AppError> {
    if !default_ws_path.exists() {
        return Err(legacy_err);
    }
    let existing = read_workspace_session_file(
        default_ws_path,
        &config.profile_name,
        &config.workspace_root,
    )?;
    let bak = unique_backup_path(dir, SESSION_FILE_NAME);
    match fs::copy(legacy_path, &bak) {
        Ok(_) => {
            if let Err(err) = write_toml_atomic(legacy_path, &existing) {
                tracing::warn!(
                    error = %err,
                    "recovered workspace session but failed to refresh session.toml"
                );
            }
            Ok(SessionLoadOutcome {
                session: existing,
                global_session_protected: false,
                recovery_workspaces: Vec::new(),
                warning: Some(
                    "Recovered workspace session after backing up corrupt session.toml.".into(),
                ),
            })
        }
        Err(err) => {
            tracing::warn!(
                error = %err,
                "failed to back up corrupt session.toml; protecting global session from overwrite"
            );
            Ok(SessionLoadOutcome {
                session: existing,
                global_session_protected: true,
                recovery_workspaces: Vec::new(),
                warning: Some(
                    "Corrupt session.toml could not be backed up; global session writes paused."
                        .into(),
                ),
            })
        }
    }
}

fn healthy_outcome(session: SessionState) -> SessionLoadOutcome {
    SessionLoadOutcome {
        session,
        global_session_protected: false,
        recovery_workspaces: Vec::new(),
        warning: None,
    }
}

#[cfg(test)]
pub(crate) fn load_or_create_session_in(
    dir: &Path,
    config: &AppConfig,
) -> Result<SessionState, AppError> {
    load_or_create_session_with_state_in(dir, config).map(|o| o.session)
}

pub(crate) fn read_existing_workspace_session_in(
    dir: &Path,
    workspace: &WorkspaceProfileConfig,
) -> Result<Option<SessionState>, AppError> {
    let ws_path = workspace_session_path(dir, &workspace.name, &workspace.root_path);
    if !ws_path.exists() {
        return Ok(None);
    }
    read_workspace_session_file(&ws_path, &workspace.name, &workspace.root_path).map(Some)
}

pub(crate) fn load_workspace_session_in(
    dir: &Path,
    config: &AppConfig,
    workspace: &WorkspaceProfileConfig,
) -> Result<SessionState, AppError> {
    let ws_path = workspace_session_path(dir, &workspace.name, &workspace.root_path);
    if ws_path.exists() {
        return read_workspace_session_file(&ws_path, &workspace.name, &workspace.root_path);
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

pub(crate) fn save_session_with_policy_in(
    dir: &Path,
    session: &SessionState,
    ws_in_recovery: bool,
    global_protected: bool,
) -> Result<(), AppError> {
    if ws_in_recovery {
        return Err(AppError::Validation(
            "session is in recovery mode; autosave blocked to preserve existing session file"
                .to_string(),
        ));
    }
    validate_session(session)?;
    let ws_path = workspace_session_path(dir, &session.active_workspace, &session.workspace_root);
    write_toml_atomic(&ws_path, session)?;
    if !global_protected {
        write_toml_atomic(&dir.join(SESSION_FILE_NAME), session)?;
    }
    Ok(())
}

pub(crate) fn try_recover_global_session_in(
    dir: &Path,
    session: &SessionState,
) -> Result<bool, AppError> {
    validate_session(session)?;
    let legacy_path = dir.join(SESSION_FILE_NAME);
    if !legacy_path.exists() {
        write_toml_atomic(&legacy_path, session)?;
        return Ok(true);
    }
    match read_session_file(&legacy_path) {
        Ok(prev) => {
            let (name, root) = (&prev.active_workspace, &prev.workspace_root);
            let ws_path = workspace_session_path(dir, name, root);
            if !ws_path.exists() || read_workspace_session_file(&ws_path, name, root).is_err() {
                // Global session is still the last valid copy of that workspace; keep protected.
                return Ok(false);
            }
            write_toml_atomic(&legacy_path, session)?;
            Ok(true)
        }
        Err(_) => {
            let bak = unique_backup_path(dir, SESSION_FILE_NAME);
            if fs::copy(&legacy_path, &bak).is_err() {
                return Ok(false);
            }
            write_toml_atomic(&legacy_path, session)?;
            Ok(true)
        }
    }
}

pub(crate) fn save_workspace_session_guarded_in(
    dir: &Path,
    session: &SessionState,
    in_recovery: bool,
) -> Result<(), AppError> {
    save_session_with_policy_in(dir, session, in_recovery, true)
}

pub(crate) fn save_session_in(dir: &Path, session: &SessionState) -> Result<(), AppError> {
    save_session_with_policy_in(dir, session, false, false)
}

fn read_workspace_session_file(
    path: &Path,
    expected_name: &str,
    expected_root: &str,
) -> Result<SessionState, AppError> {
    let session = read_session_file(path)?;
    let expected_slug = workspace_session_slug(expected_name, expected_root);
    let actual_slug = workspace_session_slug(&session.active_workspace, &session.workspace_root);
    if session.active_workspace != expected_name
        || session.workspace_root != expected_root
        || actual_slug != expected_slug
    {
        return Err(AppError::Validation(format!(
            "session file {} belongs to '{}' ({}), expected '{}' ({})",
            path.display(),
            session.active_workspace,
            session.workspace_root,
            expected_name,
            expected_root,
        )));
    }
    Ok(session)
}

fn read_session_file(path: &Path) -> Result<SessionState, AppError> {
    let raw = fs::read_to_string(path)
        .map_err(|err| AppError::Config(format!("failed to read {}: {err}", path.display())))?;
    let session: SessionState = toml::from_str(&raw)
        .map_err(|err| AppError::Config(format!("invalid TOML in {}: {err}", path.display())))?;
    validate_session(&session)?;
    Ok(session)
}
