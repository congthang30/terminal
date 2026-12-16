use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};

use crate::error::AppError;
use crate::pty::platform;

const READ_BUFFER_BYTES: usize = 16_384;
const BATCH_MAX_BYTES: usize = 65_536;
const BATCH_TRIGGER_BYTES: usize = 4_096;
const BATCH_FLUSH_WINDOW: Duration = Duration::from_millis(8);
const CHANNEL_QUEUE_CAPACITY: usize = 64;
const MIN_GRID_DIM: u16 = 1;
const MAX_GRID_DIM: u16 = 1_000;
const FALLBACK_SHELL: &str = "/bin/bash";

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PaneId(String);

impl PaneId {
    pub fn parse(raw: String) -> Result<Self, AppError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Err(AppError::Validation(
                "paneId must be 1..64 non-empty characters".to_string(),
            ));
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

pub struct PtySpawnParams {
    pub pane_id: PaneId,
    pub cols: u16,
    pub rows: u16,
    pub cwd: Option<String>,
    pub shell: Option<String>,
    pub startup_cmd: Option<String>,
}

pub trait PtyEventSink: Send + Sync + 'static {
    fn send_output(&self, bytes: Vec<u8>) -> bool;
    fn send_exit(&self, pane_id: &PaneId, exit_code: Option<u32>);
}

pub struct PtySession {
    pane_id: PaneId,
    shell_pid: u32,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    is_exited: Arc<AtomicBool>,
    reader_handle: Option<JoinHandle<()>>,
    batcher_handle: Option<JoinHandle<()>>,
    last_size: (u16, u16),
}

impl PtySession {
    pub fn spawn<S: PtyEventSink>(params: PtySpawnParams, sink: S) -> Result<Self, AppError> {
        validate_dimensions(params.cols, params.rows)?;
        let pair = open_pty_pair(params.cols, params.rows)?;
        let child = pair
            .slave
            .spawn_command(build_shell_command(&params))
            .map_err(|err| AppError::PtySpawn(err.to_string()))?;
        drop(pair.slave);

        let shell_pid = child.process_id().unwrap_or(0);
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|err| AppError::PtySpawn(err.to_string()))?;
        let mut writer = pair
            .master
            .take_writer()
            .map_err(|err| AppError::PtySpawn(err.to_string()))?;
        write_startup_command(&mut writer, params.startup_cmd.as_deref())?;

        let child_arc = Arc::new(Mutex::new(child));
        let is_exited = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(CHANNEL_QUEUE_CAPACITY);
        let sink_arc = Arc::new(sink);
        let batcher_handle = spawn_batcher_thread(rx, Arc::clone(&sink_arc));
        let reader_handle = spawn_reader_thread(
            params.pane_id.clone(),
            reader,
            tx,
            Arc::clone(&child_arc),
            Arc::clone(&is_exited),
            sink_arc,
        );
        tracing::info!(pane_id = %params.pane_id.as_str(), pid = shell_pid, "spawned PTY");
        Ok(Self {
            pane_id: params.pane_id,
            shell_pid,
            master: pair.master,
            writer,
            child: child_arc,
            is_exited,
            reader_handle: Some(reader_handle),
            batcher_handle: Some(batcher_handle),
            last_size: (params.cols, params.rows),
        })
    }

    pub fn pid(&self) -> u32 {
        self.shell_pid
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<(), AppError> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.writer
            .write_all(bytes)
            .map_err(|e| AppError::PtyIo(e.to_string()))?;
        self.writer
            .flush()
            .map_err(|e| AppError::PtyIo(e.to_string()))
    }

    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), AppError> {
        validate_dimensions(cols, rows)?;
        if self.last_size == (cols, rows) {
            return Ok(());
        }
        let size = PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        };
        self.master
            .resize(size)
            .map_err(|e| AppError::PtyIo(e.to_string()))?;
        self.last_size = (cols, rows);
        Ok(())
    }

    pub fn has_foreground_job(&self) -> bool {
        if self.is_exited.load(Ordering::Acquire) {
            return false;
        }
        let fg_pgid = self.master.process_group_leader();
        platform::has_foreground_child(fg_pgid, self.shell_pid)
    }

    pub fn terminate(mut self) {
        let fg_pgid = self.master.process_group_leader();
        if self.shell_pid > 0 && !self.is_exited.load(Ordering::Acquire) {
            platform::terminate_process_groups(self.shell_pid, fg_pgid);
        }
        if let Ok(mut guard) = self.child.lock()
            && let Err(err) = guard.kill()
        {
            tracing::debug!(pane_id = %self.pane_id.as_str(), error = %err, "child already exited");
        }
        drop(self.writer);
        drop(self.master);

        join_thread(self.reader_handle.take(), "reader", &self.pane_id);
        join_thread(self.batcher_handle.take(), "batcher", &self.pane_id);
        tracing::info!(pane_id = %self.pane_id.as_str(), pid = self.shell_pid, "terminated PTY session");
    }
}

fn open_pty_pair(cols: u16, rows: u16) -> Result<portable_pty::PtyPair, AppError> {
    let size = PtySize {
        rows,
        cols,
        pixel_width: 0,
        pixel_height: 0,
    };
    native_pty_system()
        .openpty(size)
        .map_err(|err| AppError::PtySpawn(err.to_string()))
}

fn join_thread(handle: Option<JoinHandle<()>>, role: &str, pane_id: &PaneId) {
    if let Some(h) = handle
        && h.join().is_err()
    {
        tracing::warn!(pane_id = %pane_id.as_str(), role, "PTY worker thread panicked");
    }
}

fn write_startup_command(
    writer: &mut Box<dyn Write + Send>,
    cmd: Option<&str>,
) -> Result<(), AppError> {
    let Some(trimmed) = cmd.map(str::trim).filter(|val| !val.is_empty()) else {
        return Ok(());
    };
    writer
        .write_all(format!("{trimmed}\n").as_bytes())
        .map_err(|err| AppError::PtyIo(err.to_string()))
}

fn validate_dimensions(cols: u16, rows: u16) -> Result<(), AppError> {
    if !(MIN_GRID_DIM..=MAX_GRID_DIM).contains(&cols)
        || !(MIN_GRID_DIM..=MAX_GRID_DIM).contains(&rows)
    {
        return Err(AppError::Validation(format!(
            "invalid terminal dimensions: {cols}x{rows}"
        )));
    }
    Ok(())
}

fn build_shell_command(params: &PtySpawnParams) -> CommandBuilder {
    let shell_path = params
        .shell
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .map(String::from)
        .or_else(|| std::env::var("SHELL").ok().filter(|v| !v.trim().is_empty()))
        .unwrap_or_else(|| FALLBACK_SHELL.to_string());

    let mut command = CommandBuilder::new(&shell_path);
    command.arg("-l");
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    if let Some(dir) = resolve_cwd(params.cwd.as_deref()) {
        command.cwd(dir);
    }
    command
}

fn resolve_cwd(requested: Option<&str>) -> Option<PathBuf> {
    if let Some(raw) = requested {
        let candidate = PathBuf::from(raw);
        if candidate.is_dir() {
            return Some(candidate);
        }
        tracing::warn!(
            requested_cwd = raw,
            "requested cwd missing; falling back to home"
        );
    }
    dirs::home_dir().filter(|dir| dir.is_dir())
}

fn spawn_batcher_thread<S: PtyEventSink>(
    rx: mpsc::Receiver<Vec<u8>>,
    sink: Arc<S>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        while let Ok(mut batch) = rx.recv() {
            while batch.len() < BATCH_MAX_BYTES {
                let Ok(chunk) = rx.try_recv() else { break };
                batch.extend_from_slice(&chunk);
            }
            if batch.len() >= BATCH_TRIGGER_BYTES && batch.len() < BATCH_MAX_BYTES {
                coalesce_burst(&rx, &mut batch);
            }
            if !sink.send_output(batch) {
                break;
            }
        }
    })
}

fn coalesce_burst(rx: &mpsc::Receiver<Vec<u8>>, batch: &mut Vec<u8>) {
    let deadline = Instant::now() + BATCH_FLUSH_WINDOW;
    while batch.len() < BATCH_MAX_BYTES {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match rx.recv_timeout(remaining) {
            Ok(chunk) => batch.extend_from_slice(&chunk),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn spawn_reader_thread<S: PtyEventSink>(
    pane_id: PaneId,
    mut reader: Box<dyn Read + Send>,
    tx: SyncSender<Vec<u8>>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    is_exited: Arc<AtomicBool>,
    sink: Arc<S>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut buffer = [0u8; READ_BUFFER_BYTES];
        while let Ok(count) = reader.read(&mut buffer) {
            if count == 0 || tx.send(buffer[..count].to_vec()).is_err() {
                break;
            }
        }
        drop(tx);
        let exit_code = child
            .lock()
            .ok()
            .and_then(|mut guard| guard.wait().ok())
            .map(|status| status.exit_code());
        is_exited.store(true, Ordering::Release);
        tracing::info!(pane_id = %pane_id.as_str(), ?exit_code, "PTY exited");
        sink.send_exit(&pane_id, exit_code);
    })
}
