use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::error::AppError;
use crate::pty::platform::{self, StopSignal};
use crate::pty::workers::{PtyReader, WorkerParams, spawn_io_workers};

const MIN_GRID_DIM: u16 = 1;
const MAX_GRID_DIM: u16 = 1_000;
const FALLBACK_SHELL: &str = "/bin/bash";

pub use crate::pty::{PaneId, PtyEventSink, PtySpawnParams};

pub struct PtySession {
    pane_id: PaneId,
    shell_pid: u32,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    is_exited: Arc<AtomicBool>,
    is_terminating: Arc<AtomicBool>,
    stop_signal: StopSignal,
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
        let reader = open_master_reader(pair.master.as_ref())?;
        let mut writer = pair
            .master
            .take_writer()
            .map_err(|err| AppError::PtySpawn(err.to_string()))?;
        write_startup_command(&mut writer, params.startup_cmd.as_deref())?;
        let (stop_signal, stop_watcher) =
            platform::create_stop_channel().map_err(|err| AppError::PtySpawn(err.to_string()))?;

        let child_arc = Arc::new(Mutex::new(child));
        let is_exited = Arc::new(AtomicBool::new(false));
        let is_terminating = Arc::new(AtomicBool::new(false));
        let (reader_handle, batcher_handle) = spawn_io_workers(WorkerParams {
            pane_id: params.pane_id.clone(),
            reader,
            stop_watcher,
            child: Arc::clone(&child_arc),
            is_exited: Arc::clone(&is_exited),
            is_terminating: Arc::clone(&is_terminating),
            sink: Arc::new(sink),
        });
        tracing::info!(pane_id = %params.pane_id.as_str(), pid = shell_pid, "spawned PTY");
        Ok(Self {
            pane_id: params.pane_id,
            shell_pid,
            master: pair.master,
            writer,
            child: child_arc,
            is_exited,
            is_terminating,
            stop_signal,
            reader_handle: Some(reader_handle),
            batcher_handle: Some(batcher_handle),
            last_size: (params.cols, params.rows),
        })
    }

    pub fn pid(&self) -> u32 {
        self.shell_pid
    }

    pub fn foreground_pgid(&self) -> Option<i32> {
        if self.is_exited.load(Ordering::Acquire) {
            return None;
        }
        master_process_group_leader(self.master.as_ref())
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
        let fg_pgid = master_process_group_leader(self.master.as_ref());
        platform::has_foreground_child(fg_pgid, self.shell_pid)
    }

    pub fn current_cwd(&self) -> Option<String> {
        if self.is_exited.load(Ordering::Acquire) {
            return None;
        }
        let fg_pgid = master_process_group_leader(self.master.as_ref());
        platform::process_cwd(self.shell_pid, fg_pgid)
    }

    pub fn terminate(mut self) {
        self.is_terminating.store(true, Ordering::Release);
        self.stop_signal.trigger();
        let fg_pgid = master_process_group_leader(self.master.as_ref());
        if self.shell_pid > 0 && !self.is_exited.load(Ordering::Acquire) {
            platform::terminate_process_groups(self.shell_pid, fg_pgid);
        }
        reap_child(&self.child, &self.pane_id);
        drop(self.writer);
        drop(self.master);
        join_thread(self.reader_handle.take(), "reader", &self.pane_id);
        join_thread(self.batcher_handle.take(), "batcher", &self.pane_id);
        tracing::info!(pane_id = %self.pane_id.as_str(), pid = self.shell_pid, "terminated PTY session");
    }
}

#[cfg(unix)]
fn master_process_group_leader(master: &(dyn MasterPty + Send)) -> Option<i32> {
    master.process_group_leader()
}

#[cfg(not(unix))]
fn master_process_group_leader(_master: &(dyn MasterPty + Send)) -> Option<i32> {
    None
}

#[cfg(unix)]
fn open_master_reader(master: &(dyn MasterPty + Send)) -> Result<PtyReader, AppError> {
    platform::clone_master_reader(master.as_raw_fd())
        .map_err(|err| AppError::PtySpawn(err.to_string()))
}

#[cfg(not(unix))]
fn open_master_reader(master: &(dyn MasterPty + Send)) -> Result<PtyReader, AppError> {
    master
        .try_clone_reader()
        .map_err(|err| AppError::PtySpawn(err.to_string()))
}

fn reap_child(child: &Arc<Mutex<Box<dyn Child + Send + Sync>>>, pane_id: &PaneId) {
    let Ok(mut guard) = child.lock() else {
        return;
    };
    if let Err(err) = guard.kill() {
        tracing::debug!(pane_id = %pane_id.as_str(), error = %err, "child already exited");
    }
    if let Err(err) = guard.wait() {
        tracing::debug!(pane_id = %pane_id.as_str(), error = %err, "child already reaped");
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
    command.env("TERM_PROGRAM", "ct-terminal");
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
