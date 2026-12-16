use crate::error::AppError;
use crate::views::agents::{self, AgentCliPreset};
use crate::views::docker::{self, ContainerAction, DockerContainer};
use crate::views::files::{self, FileEntry, FilePreview};
use crate::views::git::{self, GitOverview};
use crate::views::ports::{self, PortEntry};

#[tauri::command]
pub async fn ports_list() -> Result<Vec<PortEntry>, AppError> {
    tauri::async_runtime::spawn_blocking(ports::list_listening_ports)
        .await
        .map_err(|err| AppError::PtyIo(format!("ports worker failed: {err}")))?
}

#[tauri::command]
pub async fn ports_kill_pid(pid: u32) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || ports::kill_process_by_pid(pid))
        .await
        .map_err(|err| AppError::PtyIo(format!("kill worker failed: {err}")))?
}

#[tauri::command]
pub async fn docker_list() -> Result<Vec<DockerContainer>, AppError> {
    tauri::async_runtime::spawn_blocking(docker::list_containers)
        .await
        .map_err(|err| AppError::PtyIo(format!("docker worker failed: {err}")))?
}

#[tauri::command]
pub async fn docker_container_action(container_id: String, action: String) -> Result<(), AppError> {
    let parsed_action = ContainerAction::parse(&action)?;
    tauri::async_runtime::spawn_blocking(move || {
        docker::run_container_action(&container_id, parsed_action)
    })
    .await
    .map_err(|err| AppError::PtyIo(format!("docker action worker failed: {err}")))?
}

#[tauri::command]
pub async fn docker_container_logs(
    container_id: String,
    tail: Option<u32>,
) -> Result<String, AppError> {
    tauri::async_runtime::spawn_blocking(move || docker::fetch_container_logs(&container_id, tail))
        .await
        .map_err(|err| AppError::PtyIo(format!("docker logs worker failed: {err}")))?
}

#[tauri::command]
pub async fn files_list_dir(
    workspace_root: String,
    dir_path: String,
    show_hidden: bool,
) -> Result<Vec<FileEntry>, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        files::list_directory(&workspace_root, &dir_path, show_hidden)
    })
    .await
    .map_err(|err| AppError::PtyIo(format!("files list worker failed: {err}")))?
}

#[tauri::command]
pub async fn files_read_preview(
    workspace_root: String,
    file_path: String,
) -> Result<FilePreview, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        files::read_file_preview(&workspace_root, &file_path)
    })
    .await
    .map_err(|err| AppError::PtyIo(format!("files preview worker failed: {err}")))?
}

#[tauri::command]
pub async fn agents_list_available() -> Result<Vec<AgentCliPreset>, AppError> {
    tauri::async_runtime::spawn_blocking(agents::list_agent_presets)
        .await
        .map_err(|err| AppError::PtyIo(format!("agents worker failed: {err}")))
}

#[tauri::command]
pub async fn git_overview(workspace_root: String) -> Result<GitOverview, AppError> {
    tauri::async_runtime::spawn_blocking(move || git::load_overview(&workspace_root))
        .await
        .map_err(|err| AppError::PtyIo(format!("git overview worker failed: {err}")))?
}

#[tauri::command]
pub async fn git_file_diff(
    workspace_root: String,
    file_path: String,
    is_staged: bool,
    is_untracked: bool,
) -> Result<String, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        git::load_file_diff(&workspace_root, &file_path, is_staged, is_untracked)
    })
    .await
    .map_err(|err| AppError::PtyIo(format!("git diff worker failed: {err}")))?
}

#[tauri::command]
pub async fn git_commit_diff(
    workspace_root: String,
    commit_hash: String,
) -> Result<String, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        git::load_commit_diff(&workspace_root, &commit_hash)
    })
    .await
    .map_err(|err| AppError::PtyIo(format!("git commit diff worker failed: {err}")))?
}

#[tauri::command]
pub async fn git_stage_toggle(
    workspace_root: String,
    file_path: String,
    should_stage: bool,
) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        git::stage_toggle(&workspace_root, &file_path, should_stage)
    })
    .await
    .map_err(|err| AppError::PtyIo(format!("git stage worker failed: {err}")))?
}

#[tauri::command]
pub async fn git_commit(workspace_root: String, message: String) -> Result<String, AppError> {
    tauri::async_runtime::spawn_blocking(move || git::commit_staged(&workspace_root, &message))
        .await
        .map_err(|err| AppError::PtyIo(format!("git commit worker failed: {err}")))?
}

#[tauri::command]
pub async fn git_checkout_branch(workspace_root: String, branch: String) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || git::checkout_branch(&workspace_root, &branch))
        .await
        .map_err(|err| AppError::PtyIo(format!("git checkout worker failed: {err}")))?
}

#[tauri::command]
pub async fn git_sync(workspace_root: String, action: String) -> Result<String, AppError> {
    tauri::async_runtime::spawn_blocking(move || git::run_sync(&workspace_root, &action))
        .await
        .map_err(|err| AppError::PtyIo(format!("git sync worker failed: {err}")))?
}
