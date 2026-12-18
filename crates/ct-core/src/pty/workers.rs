use std::io::Read;
#[cfg(unix)]
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use portable_pty::Child;

use crate::pty::platform::StopWatcher;
#[cfg(unix)]
use crate::pty::platform::{self, ReadWait};
use crate::pty::{PaneId, PtyEventSink};

const READ_BUFFER_BYTES: usize = 16_384;
const BATCH_MAX_BYTES: usize = 65_536;
const BATCH_TRIGGER_BYTES: usize = 4_096;
const BATCH_FLUSH_WINDOW: Duration = Duration::from_millis(8);
const CHANNEL_QUEUE_CAPACITY: usize = 64;

#[cfg(unix)]
pub type PtyReader = std::fs::File;
#[cfg(not(unix))]
pub type PtyReader = Box<dyn Read + Send>;

pub struct WorkerParams<S: PtyEventSink> {
    pub pane_id: PaneId,
    pub reader: PtyReader,
    pub stop_watcher: StopWatcher,
    pub child: Arc<Mutex<Box<dyn Child + Send + Sync>>>,
    pub is_exited: Arc<AtomicBool>,
    pub is_terminating: Arc<AtomicBool>,
    pub sink: Arc<S>,
}

pub fn spawn_io_workers<S: PtyEventSink>(
    params: WorkerParams<S>,
) -> (JoinHandle<()>, JoinHandle<()>) {
    let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(CHANNEL_QUEUE_CAPACITY);
    let batcher = spawn_batcher_thread(
        rx,
        Arc::clone(&params.is_terminating),
        Arc::clone(&params.sink),
    );
    let reader = spawn_reader_thread(params, tx);
    (reader, batcher)
}

#[cfg(unix)]
fn read_next_chunk(reader: &mut PtyReader, stop: &StopWatcher, buffer: &mut [u8]) -> Option<usize> {
    match platform::wait_readable_or_stop(reader.as_raw_fd(), stop) {
        ReadWait::Readable => reader.read(buffer).ok().filter(|&count| count > 0),
        ReadWait::Stopped | ReadWait::Closed => None,
    }
}

#[cfg(not(unix))]
fn read_next_chunk(
    reader: &mut PtyReader,
    _stop: &StopWatcher,
    buffer: &mut [u8],
) -> Option<usize> {
    reader.read(buffer).ok().filter(|&count| count > 0)
}

fn spawn_batcher_thread<S: PtyEventSink>(
    rx: mpsc::Receiver<Vec<u8>>,
    is_terminating: Arc<AtomicBool>,
    sink: Arc<S>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        while let Ok(mut batch) = rx.recv() {
            if is_terminating.load(Ordering::Acquire) {
                break;
            }
            while batch.len() < BATCH_MAX_BYTES {
                let Ok(chunk) = rx.try_recv() else { break };
                batch.extend_from_slice(&chunk);
            }
            if batch.len() >= BATCH_TRIGGER_BYTES && batch.len() < BATCH_MAX_BYTES {
                coalesce_burst(&rx, &mut batch);
            }
            if is_terminating.load(Ordering::Acquire) || !sink.send_output(batch) {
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
    mut ctx: WorkerParams<S>,
    tx: SyncSender<Vec<u8>>,
) -> JoinHandle<()> {
    thread::spawn(move || {
        let mut buffer = [0u8; READ_BUFFER_BYTES];
        while let Some(count) = read_next_chunk(&mut ctx.reader, &ctx.stop_watcher, &mut buffer) {
            if ctx.is_terminating.load(Ordering::Acquire)
                || tx.send(buffer[..count].to_vec()).is_err()
            {
                break;
            }
        }
        drop(tx);
        if ctx.is_terminating.load(Ordering::Acquire) {
            return;
        }
        let exit_code = ctx
            .child
            .lock()
            .ok()
            .and_then(|mut guard| guard.wait().ok())
            .map(|status| status.exit_code());
        ctx.is_exited.store(true, Ordering::Release);
        if ctx.is_terminating.load(Ordering::Acquire) {
            return;
        }
        tracing::info!(pane_id = %ctx.pane_id.as_str(), ?exit_code, "PTY exited");
        ctx.sink.send_exit(&ctx.pane_id, exit_code);
    })
}
