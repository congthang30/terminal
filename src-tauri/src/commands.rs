use serde::Serialize;
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::{AppHandle, Emitter, State};

use crate::config::{self, AppConfig, SessionState};
use crate::error::AppError;
use crate::pty::session::{PaneId, PtyEventSink, PtySpawnParams};
use crate::state::AppState;
use crate::sysstats::SysStatsSnapshot;
use crate::views::agents::{self, AgentCliPreset};
use crate::views::docker::{self, ContainerAction, DockerContainer};
use crate::views::files::{self, FileEntry, FilePreview};
use crate::views::git::{self, GitOverview};
use crate::views::ports::{self, PortEntry};

const PTY_EXIT_EVENT: &str = "pty:exit";
const PANE_ID_HEADER: &str = "x-pane-id";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnResponse {
    pub pid: u32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ForegroundJobsResponse {
    pub busy_pane_ids: Vec<String>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct PtyExitPayload {
    pane_id: String,
    exit_code: Option<u32>,
}

struct TauriPtySink {
    app_handle: AppHandle,
    channel: Channel<InvokeResponseBody>,
}

impl PtyEventSink for TauriPtySink {
    fn send_output(&self, bytes: Vec<u8>) -> bool {
        self.channel.send(InvokeResponseBody::Raw(bytes)).is_ok()
    }

    fn send_exit(&self, pane_id: &PaneId, exit_code: Option<u32>) {
        let payload = PtyExitPayload {
            pane_id: pane_id.as_str().to_string(),
            exit_code,
        };
        if let Err(err) = self.app_handle.emit(PTY_EXIT_EVENT, payload) {
            tracing::warn!(pane_id = %pane_id.as_str(), error = %err, "failed to emit pty:exit");
        }
    }
}

#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "WHY: Tauri command arguments map 1:1 to IPC contract in PLAN.md section 4"
)]
pub fn pty_spawn(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    pane_id: String,
    cols: u16,
    rows: u16,
    cwd: Option<String>,
    shell: Option<String>,
    startup_cmd: Option<String>,
    on_output: Channel<InvokeResponseBody>,
) -> Result<SpawnResponse, AppError> {
    let parsed_id = PaneId::parse(pane_id)?;
    let sink = TauriPtySink {
        app_handle,
        channel: on_output,
    };
    let params = PtySpawnParams {
        pane_id: parsed_id,
        cols,
        rows,
        cwd,
        shell,
        startup_cmd,
    };
    let mut manager = state
        .pty_manager
        .lock()
        .map_err(|err| AppError::PtyIo(format!("pty lock poisoned: {err}")))?;
    let pid = manager.spawn(params, sink)?;
    Ok(SpawnResponse { pid })
}

#[tauri::command]
pub fn pty_write(request: Request<'_>, state: State<'_, AppState>) -> Result<(), AppError> {
    let raw_id = request
        .headers()
        .get(PANE_ID_HEADER)
        .and_then(|val| val.to_str().ok())
        .ok_or_else(|| AppError::Validation("missing x-pane-id header".to_string()))?;
    let pane_id = PaneId::parse(raw_id.to_string())?;
    let bytes = match request.body() {
        InvokeBody::Raw(raw) => raw.as_slice(),
        InvokeBody::Json(_) => {
            return Err(AppError::Validation(
                "pty_write expects raw binary body".to_string(),
            ));
        }
    };
    let mut manager = state
        .pty_manager
        .lock()
        .map_err(|err| AppError::PtyIo(format!("pty lock poisoned: {err}")))?;
    manager.write(&pane_id, bytes)
}

#[tauri::command]
pub fn pty_resize(
    state: State<'_, AppState>,
    pane_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), AppError> {
    let parsed_id = PaneId::parse(pane_id)?;
    let mut manager = state
        .pty_manager
        .lock()
        .map_err(|err| AppError::PtyIo(format!("pty lock poisoned: {err}")))?;
    manager.resize(&parsed_id, cols, rows)
}

#[tauri::command]
pub fn pty_kill(state: State<'_, AppState>, pane_id: String) -> Result<(), AppError> {
    let parsed_id = PaneId::parse(pane_id)?;
    let mut manager = state
        .pty_manager
        .lock()
        .map_err(|err| AppError::PtyIo(format!("pty lock poisoned: {err}")))?;
    manager.kill(&parsed_id)
}

#[tauri::command]
pub fn pty_has_foreground_jobs(
    state: State<'_, AppState>,
    pane_ids: Option<Vec<String>>,
) -> Result<ForegroundJobsResponse, AppError> {
    let filter = match pane_ids {
        Some(raw_ids) => Some(
            raw_ids
                .into_iter()
                .map(PaneId::parse)
                .collect::<Result<Vec<_>, _>>()?,
        ),
        None => None,
    };
    let manager = state
        .pty_manager
        .lock()
        .map_err(|err| AppError::PtyIo(format!("pty lock poisoned: {err}")))?;
    let busy_pane_ids = manager.busy_pane_ids(filter.as_deref());
    Ok(ForegroundJobsResponse { busy_pane_ids })
}

#[tauri::command]
pub fn sysstats_snapshot(state: State<'_, AppState>) -> Result<SysStatsSnapshot, AppError> {
    let stats = state
        .sysstats
        .lock()
        .map_err(|err| AppError::PtyIo(format!("sysstats lock poisoned: {err}")))?;
    Ok(stats.snapshot())
}

#[tauri::command]
pub fn config_load(state: State<'_, AppState>) -> Result<AppConfig, AppError> {
    let loaded = config::load_or_create_config()?;
    if let Ok(mut guard) = state.config.write() {
        *guard = loaded.clone();
    }
    Ok(loaded)
}

#[tauri::command]
pub fn config_save(state: State<'_, AppState>, config_value: AppConfig) -> Result<(), AppError> {
    config::save_config(&config_value)?;
    if let Ok(mut guard) = state.config.write() {
        *guard = config_value;
    }
    Ok(())
}

#[tauri::command]
pub fn session_load(state: State<'_, AppState>) -> Result<SessionState, AppError> {
    let cfg = state
        .config
        .read()
        .map_err(|err| AppError::Config(format!("config lock poisoned: {err}")))?
        .clone();
    config::load_or_create_session(&cfg)
}

#[tauri::command]
pub fn session_save(session: SessionState) -> Result<(), AppError> {
    config::save_session(&session)
}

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
