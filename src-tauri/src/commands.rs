use std::sync::{Arc, Mutex, MutexGuard};

use serde::Serialize;
use tauri::ipc::{Channel, InvokeBody, InvokeResponseBody, Request};
use tauri::{AppHandle, Emitter, State};

use crate::config::{self, AppConfig, SessionState};
use crate::error::AppError;
use crate::pty::PtyManager;
use crate::pty::session::{PaneId, PtyEventSink, PtySession, PtySpawnParams};
use crate::state::AppState;
use crate::sysstats::SysStatsSnapshot;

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

fn lock_pty(manager: &Mutex<PtyManager>) -> Result<MutexGuard<'_, PtyManager>, AppError> {
    manager
        .lock()
        .map_err(|err| AppError::PtyIo(format!("pty lock poisoned: {err}")))
}

async fn run_blocking<T, F>(task: F) -> Result<T, AppError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, AppError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(task)
        .await
        .map_err(|err| AppError::PtyIo(format!("worker task failed: {err}")))?
}

#[tauri::command]
#[expect(
    clippy::too_many_arguments,
    reason = "WHY: Tauri command arguments map 1:1 to IPC contract in PLAN.md section 4"
)]
pub async fn pty_spawn(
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
        pane_id: parsed_id.clone(),
        cols,
        rows,
        cwd,
        shell,
        startup_cmd,
    };
    let manager_arc = Arc::clone(&state.pty_manager);
    let pid = run_blocking(move || {
        let previous = lock_pty(&manager_arc)?.take_session(&parsed_id);
        if let Some(session) = previous {
            session.terminate();
        }
        let session = PtySession::spawn(params, sink)?;
        let pid = session.pid();
        let replaced = lock_pty(&manager_arc)?.insert_session(parsed_id, session);
        if let Some(stale) = replaced {
            stale.terminate();
        }
        Ok(pid)
    })
    .await?;
    Ok(SpawnResponse { pid })
}

#[tauri::command]
pub async fn pty_write(request: Request<'_>, state: State<'_, AppState>) -> Result<(), AppError> {
    let raw_id = request
        .headers()
        .get(PANE_ID_HEADER)
        .and_then(|val| val.to_str().ok())
        .ok_or_else(|| AppError::Validation("missing x-pane-id header".to_string()))?;
    let pane_id = PaneId::parse(raw_id.to_string())?;
    let bytes = match request.body() {
        InvokeBody::Raw(raw) => raw.clone(),
        InvokeBody::Json(_) => {
            return Err(AppError::Validation(
                "pty_write expects raw binary body".to_string(),
            ));
        }
    };
    let manager_arc = Arc::clone(&state.pty_manager);
    run_blocking(move || lock_pty(&manager_arc)?.write(&pane_id, &bytes)).await
}

#[tauri::command]
pub async fn pty_resize(
    state: State<'_, AppState>,
    pane_id: String,
    cols: u16,
    rows: u16,
) -> Result<(), AppError> {
    let parsed_id = PaneId::parse(pane_id)?;
    let manager_arc = Arc::clone(&state.pty_manager);
    run_blocking(move || lock_pty(&manager_arc)?.resize(&parsed_id, cols, rows)).await
}

#[tauri::command]
pub async fn pty_kill(state: State<'_, AppState>, pane_id: String) -> Result<(), AppError> {
    let parsed_id = PaneId::parse(pane_id)?;
    let manager_arc = Arc::clone(&state.pty_manager);
    run_blocking(move || {
        let session = lock_pty(&manager_arc)?
            .take_session(&parsed_id)
            .ok_or_else(|| AppError::PtyNotFound(parsed_id.as_str().to_string()))?;
        session.terminate();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn pty_has_foreground_jobs(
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
    let manager_arc = Arc::clone(&state.pty_manager);
    let busy_pane_ids = run_blocking(move || {
        let manager = lock_pty(&manager_arc)?;
        Ok(manager.busy_pane_ids(filter.as_deref()))
    })
    .await?;
    Ok(ForegroundJobsResponse { busy_pane_ids })
}

#[tauri::command]
pub async fn pty_get_cwd(
    state: State<'_, AppState>,
    pane_id: String,
) -> Result<Option<String>, AppError> {
    let parsed_id = PaneId::parse(pane_id)?;
    let manager_arc = Arc::clone(&state.pty_manager);
    run_blocking(move || Ok(lock_pty(&manager_arc)?.current_cwd(&parsed_id))).await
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
pub async fn config_load(state: State<'_, AppState>) -> Result<AppConfig, AppError> {
    let config_arc = Arc::clone(&state.config);
    run_blocking(move || {
        let loaded = config::load_or_create_config()?;
        if let Ok(mut guard) = config_arc.write() {
            *guard = loaded.clone();
        }
        Ok(loaded)
    })
    .await
}

#[tauri::command]
pub async fn config_save(
    state: State<'_, AppState>,
    config_value: AppConfig,
) -> Result<(), AppError> {
    let config_arc = Arc::clone(&state.config);
    run_blocking(move || {
        config::save_config(&config_value)?;
        if let Ok(mut guard) = config_arc.write() {
            *guard = config_value;
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn session_load(state: State<'_, AppState>) -> Result<SessionState, AppError> {
    let config_arc = Arc::clone(&state.config);
    run_blocking(move || {
        let cfg = config_arc
            .read()
            .map_err(|err| AppError::Config(format!("config lock poisoned: {err}")))?
            .clone();
        config::load_or_create_session(&cfg)
    })
    .await
}

#[tauri::command]
pub async fn session_save(session: SessionState) -> Result<(), AppError> {
    run_blocking(move || config::save_session(&session)).await
}
