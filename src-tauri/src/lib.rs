mod logging;

use anyhow::{Context, Result};

pub fn run() -> Result<()> {
    let _log_guard = logging::init_logging()?;
    tracing::info!("starting ct-terminal");

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_clipboard_manager::init())
        .run(tauri::generate_context!())
        .context("error while running tauri application")?;

    Ok(())
}
