use std::collections::VecDeque;
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use alacritty_terminal::event::{Event as TermEvent, EventListener};
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::terminal_snapshot::{RenderSnapshot, capture_snapshot};

const SCROLLBACK_LINES: usize = 10_000;
const READ_BUF_BYTES: usize = 16_384;
const BATCH_MAX_BYTES: usize = 65_536;
const BATCH_FLUSH_MS: u64 = 8;
const MAX_DRAIN_BYTES_PER_FRAME: usize = 262_144;

#[derive(Clone, Copy)]
pub struct GridSize {
    pub cols: usize,
    pub rows: usize,
}

impl Dimensions for GridSize {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

#[derive(Clone)]
pub struct SpikeEventProxy {
    title: Arc<Mutex<String>>,
    pty_responses: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl SpikeEventProxy {
    pub fn new() -> Self {
        Self {
            title: Arc::new(Mutex::new(String::from("gpui-spike"))),
            pty_responses: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn current_title(&self) -> String {
        self.title.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl EventListener for SpikeEventProxy {
    fn send_event(&self, event: TermEvent) {
        match event {
            TermEvent::Title(next) => {
                if let Ok(mut guard) = self.title.lock() {
                    *guard = next;
                }
            }
            TermEvent::PtyWrite(text) => {
                if let Ok(mut guard) = self.pty_responses.lock() {
                    guard.push(text.into_bytes());
                }
            }
            _ => {}
        }
    }
}

pub struct TerminalEngine {
    term: Term<SpikeEventProxy>,
    parser: Processor<StdSyncHandler>,
    proxy: SpikeEventProxy,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    output_queue: Arc<Mutex<VecDeque<Vec<u8>>>>,
    has_dirty_output: Arc<AtomicBool>,
    is_exited: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    _reader_thread: JoinHandle<()>,
    _batcher_thread: JoinHandle<()>,
    cols: u16,
    rows: u16,
}

impl TerminalEngine {
    pub fn spawn(
        cols: u16,
        rows: u16,
        cmd_override: Option<(&str, &[&str])>,
    ) -> Result<Self, String> {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|err| format!("openpty failed: {err}"))?;
        let child = pair
            .slave
            .spawn_command(build_command(cmd_override))
            .map_err(|err| format!("spawn failed: {err}"))?;
        drop(pair.slave);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|err| format!("clone reader failed: {err}"))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|err| format!("take writer failed: {err}"))?;

        let output_queue = Arc::new(Mutex::new(VecDeque::new()));
        let has_dirty_output = Arc::new(AtomicBool::new(false));
        let is_exited = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(64);

        let reader_thread = spawn_reader(
            reader,
            child,
            tx,
            Arc::clone(&stop_flag),
            Arc::clone(&is_exited),
        );
        let batcher_thread = spawn_batcher(
            rx,
            Arc::clone(&output_queue),
            Arc::clone(&has_dirty_output),
            Arc::clone(&stop_flag),
        );

        let proxy = SpikeEventProxy::new();
        let config = TermConfig {
            scrolling_history: SCROLLBACK_LINES,
            ..TermConfig::default()
        };
        let dims = GridSize {
            cols: usize::from(cols),
            rows: usize::from(rows),
        };
        let term = Term::new(config, &dims, proxy.clone());

        Ok(Self {
            term,
            parser: Processor::new(),
            proxy,
            master: pair.master,
            writer,
            output_queue,
            has_dirty_output,
            is_exited,
            stop_flag,
            _reader_thread: reader_thread,
            _batcher_thread: batcher_thread,
            cols,
            rows,
        })
    }

    pub fn drain_output(&mut self) -> usize {
        if !self.has_dirty_output.swap(false, Ordering::AcqRel) {
            return 0;
        }
        let mut drained = 0usize;
        loop {
            let next = self
                .output_queue
                .lock()
                .ok()
                .and_then(|mut q| q.pop_front());
            let Some(chunk) = next else { break };
            drained += chunk.len();
            self.parser.advance(&mut self.term, &chunk);
            if drained >= MAX_DRAIN_BYTES_PER_FRAME {
                self.has_dirty_output.store(true, Ordering::Release);
                break;
            }
        }
        let responses: Vec<Vec<u8>> = self
            .proxy
            .pty_responses
            .lock()
            .map(|mut guard| guard.drain(..).collect())
            .unwrap_or_default();
        for resp in responses {
            if let Err(err) = self.write_bytes(&resp) {
                eprintln!("[gpui-spike] pty response write failed: {err}");
            }
        }
        drained
    }

    pub fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Ok(());
        }
        self.writer
            .write_all(bytes)
            .and_then(|()| self.writer.flush())
            .map_err(|err| format!("pty write failed: {err}"))
    }

    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(2);
        let rows = rows.max(1);
        if self.cols == cols && self.rows == rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        if let Err(err) = self.master.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        }) {
            eprintln!("[gpui-spike] pty resize failed: {err}");
        }
        self.term.resize(GridSize {
            cols: usize::from(cols),
            rows: usize::from(rows),
        });
    }

    pub fn scroll_lines(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn is_exited(&self) -> bool {
        self.is_exited.load(Ordering::Acquire)
    }

    pub fn snapshot(&self) -> RenderSnapshot {
        capture_snapshot(&self.term, self.cols, self.rows, self.proxy.current_title())
    }
}

impl Drop for TerminalEngine {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
    }
}

fn build_command(cmd_override: Option<(&str, &[&str])>) -> CommandBuilder {
    let mut cmd = match cmd_override {
        Some((prog, args)) => {
            let mut builder = CommandBuilder::new(prog);
            for arg in args {
                builder.arg(arg);
            }
            builder
        }
        None => {
            let shell = std::env::var("SHELL").unwrap_or_else(|_| "/bin/bash".to_string());
            let mut builder = CommandBuilder::new(shell);
            builder.arg("-l");
            builder
        }
    };
    cmd.env("TERM", "xterm-256color");
    cmd.env("COLORTERM", "truecolor");
    cmd.env("TERM_PROGRAM", "ct-terminal");
    cmd
}

fn spawn_reader(
    mut reader: Box<dyn Read + Send>,
    mut child: Box<dyn portable_pty::Child + Send + Sync>,
    tx: mpsc::SyncSender<Vec<u8>>,
    stop: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut buf = [0u8; READ_BUF_BYTES];
        while !stop.load(Ordering::Acquire) {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) if tx.send(buf[..n].to_vec()).is_err() => break,
                Ok(_) => {}
            }
        }
        if let Err(err) = child.wait() {
            eprintln!("[gpui-spike] child wait error: {err}");
        }
        exited.store(true, Ordering::Release);
    })
}

fn spawn_batcher(
    rx: mpsc::Receiver<Vec<u8>>,
    queue: Arc<Mutex<VecDeque<Vec<u8>>>>,
    dirty: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        while let Ok(mut batch) = rx.recv() {
            if stop.load(Ordering::Acquire) {
                break;
            }
            let deadline = Instant::now() + Duration::from_millis(BATCH_FLUSH_MS);
            while batch.len() < BATCH_MAX_BYTES {
                let rem = deadline.saturating_duration_since(Instant::now());
                if rem.is_zero() {
                    break;
                }
                match rx.recv_timeout(rem) {
                    Ok(chunk) => batch.extend_from_slice(&chunk),
                    Err(_) => break,
                }
            }
            if let Ok(mut q) = queue.lock() {
                q.push_back(batch);
            }
            dirty.store(true, Ordering::Release);
        }
    })
}
