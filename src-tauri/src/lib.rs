mod commands;
mod error;
mod logging;
mod pty;
mod state;
mod sysstats;

use anyhow::{Context, Result};
use tauri::{Manager, RunEvent};

use crate::state::AppState;

pub fn run() -> Result<()> {
    let _log_guard = logging::init_logging()?;
    tracing::info!("starting ct-terminal");

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(AppState::new())
        .setup(|app| {
            let state = app.state::<AppState>();
            if let Ok(mut stats) = state.sysstats.lock() {
                stats.start_poller(app.handle().clone());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::pty_spawn,
            commands::pty_write,
            commands::pty_resize,
            commands::pty_kill,
            commands::pty_has_foreground_jobs,
            commands::sysstats_snapshot,
        ])
        .build(tauri::generate_context!())
        .context("error while building tauri application")?;

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            if let Ok(mut stats) = state.sysstats.lock() {
                stats.stop();
            }
            if let Ok(mut manager) = state.pty_manager.lock() {
                manager.kill_all();
            }
        }
    });

    Ok(())
}
