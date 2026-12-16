mod commands;
mod config;
mod config_types;
mod error;
mod logging;
mod pty;
mod state;
mod sysstats;
mod view_commands;
mod views;

use anyhow::{Context, Result};
use tauri::{Manager, RunEvent};

use crate::state::AppState;

pub fn run() -> Result<()> {
    let _log_guard = logging::init_logging()?;
    tracing::info!("starting ct-terminal");

    let initial_config = match config::load_or_create_config() {
        Ok(cfg) => cfg,
        Err(err) => {
            tracing::warn!(error = %err, "using default config because config.toml failed to load");
            config::AppConfig::default()
        }
    };

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .manage(AppState::new(initial_config))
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
            commands::pty_get_cwd,
            commands::sysstats_snapshot,
            commands::config_load,
            commands::config_save,
            commands::session_load,
            commands::session_save,
            view_commands::ports_list,
            view_commands::ports_kill_pid,
            view_commands::docker_list,
            view_commands::docker_container_action,
            view_commands::docker_container_logs,
            view_commands::files_list_dir,
            view_commands::files_read_preview,
            view_commands::agents_list_available,
            view_commands::git_overview,
            view_commands::git_file_diff,
            view_commands::git_commit_diff,
            view_commands::git_stage_toggle,
            view_commands::git_commit,
            view_commands::git_checkout_branch,
            view_commands::git_sync,
        ])
        .build(tauri::generate_context!())
        .context("error while building tauri application")?;

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            let state = app_handle.state::<AppState>();
            if let Ok(mut stats) = state.sysstats.lock() {
                stats.stop();
            }
            let sessions = state
                .pty_manager
                .lock()
                .map(|mut manager| manager.take_all())
                .unwrap_or_default();
            for session in sessions {
                session.terminate();
            }
        }
    });

    Ok(())
}
