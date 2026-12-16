use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use alacritty_terminal::event::{Event as TermEvent, EventListener};
use alacritty_terminal::grid::Dimensions;

#[derive(Debug, Clone)]
pub struct TerminalLaunchConfig {
    pub pane_id: PaneId,
    pub cwd: Option<String>,
    pub shell: Option<String>,
    pub startup_cmd: Option<String>,
}

#[derive(Debug, Default)]
pub struct DrainResult {
    pub bytes_drained: usize,
    pub new_title: Option<String>,
    pub exited: Option<Option<u32>>,
}

#[derive(Debug, Clone, Default)]
pub struct TerminalRuntimeInfo {
    pub shell_pid: u32,
    pub foreground_pgid: Option<i32>,
    pub is_exited: bool,
    pub exit_code: Option<u32>,
    pub has_spawn_error: bool,
    pub has_foreground_job: bool,
    pub age_secs: u64,
}

pub fn format_exit_banner(
    spawn_error: Option<&str>,
    exit_status: Option<Option<u32>>,
) -> Option<String> {
    if let Some(err) = spawn_error {
        return Some(format!("[spawn failed: {err}] — Enter to restart"));
    }
    exit_status.map(|code| {
        let text = code.map_or_else(|| "?".to_string(), |c| c.to_string());
        format!("[exited: code {text}] — Enter to restart")
    })
}

use ct_core::pty::{PaneId, PtyEventSink};

#[derive(Clone, Copy)]
pub(crate) struct GridSize {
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
pub(crate) struct TermEventProxy {
    title: Arc<Mutex<Option<String>>>,
    pty_responses: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl TermEventProxy {
    pub(crate) fn new() -> Self {
        Self {
            title: Arc::new(Mutex::new(None)),
            pty_responses: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub(crate) fn take_title(&self) -> Option<String> {
        self.title.lock().ok().and_then(|mut guard| guard.take())
    }

    pub(crate) fn drain_responses(&self) -> Vec<Vec<u8>> {
        self.pty_responses
            .lock()
            .map(|mut guard| guard.drain(..).collect())
            .unwrap_or_default()
    }
}

impl EventListener for TermEventProxy {
    fn send_event(&self, event: TermEvent) {
        match event {
            TermEvent::Title(next) => {
                if let Ok(mut guard) = self.title.lock() {
                    *guard = Some(next);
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

pub(crate) struct SharedSinkState {
    output_queue: Mutex<VecDeque<Vec<u8>>>,
    has_dirty_output: AtomicBool,
    exit_event: Mutex<Option<Option<u32>>>,
}

impl SharedSinkState {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            output_queue: Mutex::new(VecDeque::new()),
            has_dirty_output: AtomicBool::new(false),
            exit_event: Mutex::new(None),
        })
    }

    pub(crate) fn take_dirty(&self) -> bool {
        self.has_dirty_output.swap(false, Ordering::AcqRel)
    }

    pub(crate) fn mark_dirty(&self) {
        self.has_dirty_output.store(true, Ordering::Release);
    }

    pub(crate) fn pop_chunk(&self) -> Option<Vec<u8>> {
        self.output_queue
            .lock()
            .ok()
            .and_then(|mut q| q.pop_front())
    }

    pub(crate) fn take_exit(&self) -> Option<Option<u32>> {
        self.exit_event.lock().ok().and_then(|mut slot| slot.take())
    }
}

pub(crate) struct ChannelPtySink {
    pub shared: Arc<SharedSinkState>,
}

impl PtyEventSink for ChannelPtySink {
    fn send_output(&self, bytes: Vec<u8>) -> bool {
        if let Ok(mut queue) = self.shared.output_queue.lock() {
            queue.push_back(bytes);
        }
        self.shared.mark_dirty();
        true
    }

    fn send_exit(&self, _pane_id: &PaneId, exit_code: Option<u32>) {
        if let Ok(mut slot) = self.shared.exit_event.lock() {
            *slot = Some(exit_code);
        }
        self.shared.mark_dirty();
    }
}
