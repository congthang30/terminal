use std::collections::VecDeque;
use std::sync::Arc;
use std::time::{Duration, Instant};

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::{Column, Line, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{Config as TermConfig, Term, TermMode};
use alacritty_terminal::vte::ansi::{Processor, StdSyncHandler};
use ct_core::error::AppError;
use ct_core::pty::session::PtySession;
use ct_core::pty::{PaneId, PtySpawnParams};

use crate::DEFAULT_SCROLLBACK_LINES;
use crate::input_encode::extract_url_at_column;
use crate::palette::TerminalPalette;
use crate::session_sink::{
    ChannelPtySink, DrainResult, GridSize, SharedSinkState, TermEventProxy, TerminalLaunchConfig,
    TerminalRuntimeInfo, format_exit_banner,
};
use crate::snapshot::{RenderSnapshot, capture_snapshot};

const MAX_DRAIN_BYTES_PER_FRAME: usize = 131_072;
const RESIZE_DEBOUNCE: Duration = Duration::from_millis(40);

pub struct TerminalSession {
    launch: TerminalLaunchConfig,
    term: Term<TermEventProxy>,
    parser: Processor<StdSyncHandler>,
    proxy: TermEventProxy,
    pty: Option<PtySession>,
    sink_state: Arc<SharedSinkState>,
    write_queue: VecDeque<Vec<u8>>,
    exit_status: Option<Option<u32>>,
    spawn_error: Option<String>,
    cols: u16,
    rows: u16,
    pending_resize: Option<(u16, u16, Instant)>,
    spawned_at: Instant,
}

impl TerminalSession {
    pub fn spawn(launch: TerminalLaunchConfig, cols: u16, rows: u16) -> Self {
        let cols = cols.max(2);
        let rows = rows.max(1);
        let proxy = TermEventProxy::new();
        let config = TermConfig {
            scrolling_history: DEFAULT_SCROLLBACK_LINES,
            ..TermConfig::default()
        };
        let dims = GridSize {
            cols: usize::from(cols),
            rows: usize::from(rows),
        };
        let term = Term::new(config, &dims, proxy.clone());
        let mut session = Self {
            launch,
            term,
            parser: Processor::new(),
            proxy,
            pty: None,
            sink_state: SharedSinkState::new(),
            write_queue: VecDeque::new(),
            exit_status: None,
            spawn_error: None,
            cols,
            rows,
            pending_resize: None,
            spawned_at: Instant::now(),
        };
        session.spawn_pty_inner();
        session
    }

    pub fn pane_id(&self) -> &PaneId {
        &self.launch.pane_id
    }

    pub fn is_exited(&self) -> bool {
        self.exit_status.is_some() || self.spawn_error.is_some()
    }

    pub fn has_error(&self) -> bool {
        self.spawn_error.is_some() || matches!(self.exit_status, Some(Some(code)) if code != 0)
    }

    pub fn runtime_info(&self) -> TerminalRuntimeInfo {
        TerminalRuntimeInfo {
            shell_pid: self.pty.as_ref().map_or(0, PtySession::pid),
            foreground_pgid: self.pty.as_ref().and_then(PtySession::foreground_pgid),
            is_exited: self.is_exited(),
            exit_code: self.exit_status.flatten(),
            has_spawn_error: self.spawn_error.is_some(),
            has_foreground_job: self.has_foreground_job(),
            age_secs: self.spawned_at.elapsed().as_secs(),
        }
    }

    pub fn exit_banner_text(&self) -> Option<String> {
        format_exit_banner(self.spawn_error.as_deref(), self.exit_status)
    }

    pub fn has_foreground_job(&self) -> bool {
        self.pty
            .as_ref()
            .is_some_and(PtySession::has_foreground_job)
    }

    pub fn current_cwd(&self) -> Option<String> {
        self.pty.as_ref().and_then(PtySession::current_cwd)
    }

    pub fn mode(&self) -> TermMode {
        *self.term.mode()
    }

    pub fn enqueue_write(&mut self, bytes: Vec<u8>) -> Result<bool, AppError> {
        if self.is_exited() || bytes.is_empty() {
            return Ok(false);
        }
        self.write_queue.push_back(bytes);
        let Some(pty) = self.pty.as_mut() else {
            self.write_queue.clear();
            return Ok(false);
        };
        while let Some(chunk) = self.write_queue.pop_front() {
            pty.write(&chunk)?;
        }
        Ok(true)
    }

    pub fn request_resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(2);
        let rows = rows.max(1);
        if self.cols == cols && self.rows == rows {
            self.pending_resize = None;
            return;
        }
        self.pending_resize = Some((cols, rows, Instant::now()));
    }

    pub fn apply_pending_resize(&mut self, force: bool) {
        let Some((cols, rows, requested_at)) = self.pending_resize else {
            return;
        };
        if !force && requested_at.elapsed() < RESIZE_DEBOUNCE {
            return;
        }
        self.pending_resize = None;
        if self.cols == cols && self.rows == rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        self.term.resize(GridSize {
            cols: usize::from(cols),
            rows: usize::from(rows),
        });
        if let Some(pty) = self.pty.as_mut()
            && let Err(err) = pty.resize(cols, rows)
        {
            tracing::warn!(pane_id = %self.launch.pane_id.as_str(), error = %err, "PTY resize failed");
        }
    }

    pub fn drain_frame(&mut self) -> DrainResult {
        self.apply_pending_resize(false);
        let mut result = DrainResult::default();
        if self.sink_state.take_dirty() {
            let mut drained = 0usize;
            while let Some(chunk) = self.sink_state.pop_chunk() {
                drained += chunk.len();
                self.parser.advance(&mut self.term, &chunk);
                if drained >= MAX_DRAIN_BYTES_PER_FRAME {
                    self.sink_state.mark_dirty();
                    break;
                }
            }
            result.bytes_drained = drained;
            for resp in self.proxy.drain_responses() {
                if let Err(err) = self.enqueue_write(resp) {
                    tracing::debug!(error = %err, "failed to forward terminal response");
                }
            }
            if let Some(code) = self.sink_state.take_exit() {
                self.exit_status = Some(code);
                self.write_queue.clear();
                result.exited = Some(code);
            }
        }
        result.new_title = self.proxy.take_title();
        result
    }

    pub fn restart(&mut self) {
        self.terminate_pty_async();
        self.write_queue.clear();
        self.exit_status = None;
        self.spawn_error = None;
        self.spawned_at = Instant::now();
        self.sink_state = SharedSinkState::new();
        self.term.selection = None;
        self.spawn_pty_inner();
    }

    pub fn terminate_sync(&mut self) {
        if let Some(pty) = self.pty.take() {
            pty.terminate();
        }
    }

    pub fn terminate_pty_async(&mut self) {
        if let Some(pty) = self.pty.take() {
            std::thread::spawn(move || pty.terminate());
        }
    }

    pub fn scroll_lines(&mut self, delta: i32) {
        self.term.scroll_display(Scroll::Delta(delta));
    }

    pub fn start_selection(&mut self, col: usize, row: usize, kind: SelectionType) {
        let point = self.viewport_to_grid_point(col, row);
        self.term.selection = Some(Selection::new(kind, point, Side::Left));
    }

    pub fn update_selection(&mut self, col: usize, row: usize) {
        let point = self.viewport_to_grid_point(col, row);
        if let Some(sel) = self.term.selection.as_mut() {
            sel.update(point, Side::Right);
        }
    }

    pub fn clear_selection(&mut self) {
        self.term.selection = None;
    }

    pub fn selected_text(&self) -> Option<String> {
        self.term
            .selection_to_string()
            .filter(|text| !text.is_empty())
    }

    pub fn hyperlink_at(&self, col: usize, row: usize) -> Option<String> {
        let point = self.viewport_to_grid_point(col, row);
        if let Some(link) = self.term.grid()[point].hyperlink() {
            return Some(link.uri().to_string());
        }
        let num_cols = usize::from(self.cols);
        let mut line_text = String::with_capacity(num_cols);
        for c in 0..num_cols {
            let cell = &self.term.grid()[Point::new(point.line, Column(c))];
            line_text.push(if cell.c == '\0' { ' ' } else { cell.c });
        }
        extract_url_at_column(&line_text, col)
    }

    pub fn snapshot(&self, palette: &TerminalPalette) -> RenderSnapshot {
        capture_snapshot(&self.term, self.cols, self.rows, palette)
    }

    fn viewport_to_grid_point(&self, col: usize, row: usize) -> Point {
        let offset = self.term.grid().display_offset() as i32;
        let clamped_col = col.min(usize::from(self.cols).saturating_sub(1));
        let clamped_row = row.min(usize::from(self.rows).saturating_sub(1));
        Point::new(Line(clamped_row as i32 - offset), Column(clamped_col))
    }

    fn spawn_pty_inner(&mut self) {
        let params = PtySpawnParams {
            pane_id: self.launch.pane_id.clone(),
            cols: self.cols,
            rows: self.rows,
            cwd: self.launch.cwd.clone(),
            shell: self.launch.shell.clone(),
            startup_cmd: self.launch.startup_cmd.clone(),
        };
        let sink = ChannelPtySink {
            shared: Arc::clone(&self.sink_state),
        };
        match PtySession::spawn(params, sink) {
            Ok(pty) => self.pty = Some(pty),
            Err(err) => {
                tracing::error!(pane_id = %self.launch.pane_id.as_str(), error = %err, "PTY spawn failed");
                self.spawn_error = Some(err.to_string());
            }
        }
    }
}

impl Drop for TerminalSession {
    fn drop(&mut self) {
        self.terminate_pty_async();
    }
}
