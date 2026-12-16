use std::fs;
use std::path::PathBuf;

use anyhow::{Context, Result};
use tracing_appender::non_blocking::WorkerGuard;
use tracing_subscriber::EnvFilter;

const APP_LOG_DIR_NAME: &str = "ct-terminal";
const LOG_SUBDIR: &str = "logs";
const LOG_FILE_PREFIX: &str = "ct-terminal.log";
const DEFAULT_LOG_FILTER: &str = "ct_core=info,ct_terminal_view=info,ct_app=info,warn";

pub fn init_logging() -> Result<WorkerGuard> {
    let log_dir = resolve_log_dir()?;
    fs::create_dir_all(&log_dir)
        .with_context(|| format!("failed to create log directory {}", log_dir.display()))?;

    let file_appender = tracing_appender::rolling::daily(&log_dir, LOG_FILE_PREFIX);
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let env_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(DEFAULT_LOG_FILTER));

    tracing_subscriber::fmt()
        .with_env_filter(env_filter)
        .with_ansi(false)
        .with_writer(non_blocking)
        .try_init()
        .map_err(|err| anyhow::anyhow!("failed to initialize tracing subscriber: {err}"))?;

    Ok(guard)
}

fn resolve_log_dir() -> Result<PathBuf> {
    let base_dir = dirs::data_local_dir()
        .or_else(dirs::config_dir)
        .context("unable to resolve local data directory for logging")?;
    Ok(base_dir.join(APP_LOG_DIR_NAME).join(LOG_SUBDIR))
}
