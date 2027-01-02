use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, SyncSender, TrySendError};
use std::thread::{self, JoinHandle};

use crate::context::error::ContextError;
use crate::context::session_catalog_leases::SessionLeaseGuard;
use crate::context::store::{ContextStore, StoreConfig};

pub const WORKER_QUEUE_CAPACITY: usize = 64;
pub const WORKER_MAX_QUEUED_BYTES: usize = 2 * 1024 * 1024;

type JobFn = Box<dyn FnOnce(&mut ContextStore) + Send + 'static>;

enum WorkerMessage {
    Run {
        generation: u64,
        estimated_bytes: usize,
        job: JobFn,
    },
    Shutdown,
}

pub struct ContextWorker {
    tx: Option<SyncSender<WorkerMessage>>,
    generation: Arc<AtomicU64>,
    queued_bytes: Arc<AtomicUsize>,
    shutdown_flag: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl ContextWorker {
    pub fn spawn(db_path: PathBuf, config: StoreConfig) -> Result<Self, ContextError> {
        Self::spawn_with_lease(db_path, config, None)
    }

    pub fn spawn_with_lease(
        db_path: PathBuf,
        config: StoreConfig,
        lease: Option<SessionLeaseGuard>,
    ) -> Result<Self, ContextError> {
        let (tx, rx) = mpsc::sync_channel::<WorkerMessage>(WORKER_QUEUE_CAPACITY);
        let generation = Arc::new(AtomicU64::new(1));
        let queued_bytes = Arc::new(AtomicUsize::new(0));
        let shutdown_flag = Arc::new(AtomicBool::new(false));

        let worker_gen = Arc::clone(&generation);
        let worker_bytes = Arc::clone(&queued_bytes);
        let worker_stop = Arc::clone(&shutdown_flag);
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), ContextError>>(1);

        let handle = thread::Builder::new()
            .name("ct-context-db".to_string())
            .spawn(move || {
                // Keep session lease alive inside the worker thread until ContextStore is fully closed.
                let _lease = lease;
                let mut store = match ContextStore::open(&db_path, config) {
                    Ok(s) => {
                        if init_tx.send(Ok(())).is_err() {
                            return;
                        }
                        s
                    }
                    Err(err) => {
                        if init_tx.send(Err(err)).is_err() {
                            tracing::debug!("context worker init receiver dropped");
                        }
                        return;
                    }
                };
                while let Ok(msg) = rx.recv() {
                    if worker_stop.load(Ordering::SeqCst) {
                        break;
                    }
                    match msg {
                        WorkerMessage::Run {
                            generation: job_gen,
                            estimated_bytes,
                            job,
                        } => {
                            worker_bytes.fetch_sub(estimated_bytes, Ordering::SeqCst);
                            if job_gen == worker_gen.load(Ordering::SeqCst) {
                                job(&mut store);
                            }
                        }
                        WorkerMessage::Shutdown => break,
                    }
                }
                drop(store);
                drop(_lease);
            })
            .map_err(|_| ContextError::busy("failed to spawn context worker"))?;

        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                tx: Some(tx),
                generation,
                queued_bytes,
                shutdown_flag,
                handle: Some(handle),
            }),
            Ok(Err(err)) => {
                if handle.join().is_err() {
                    tracing::debug!("context worker thread panicked during init");
                }
                Err(err)
            }
            Err(_) => {
                if handle.join().is_err() {
                    tracing::debug!("context worker thread panicked during init");
                }
                Err(ContextError::busy("context worker terminated during init"))
            }
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    pub fn cancel_pending(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn try_submit<T, F>(
        &self,
        estimated_bytes: usize,
        f: F,
    ) -> Result<mpsc::Receiver<Result<T, ContextError>>, ContextError>
    where
        T: Send + 'static,
        F: FnOnce(&mut ContextStore) -> Result<T, ContextError> + Send + 'static,
    {
        let Some(ref tx) = self.tx else {
            return Err(ContextError::busy("worker shut down"));
        };
        let current = self
            .queued_bytes
            .fetch_add(estimated_bytes, Ordering::SeqCst);
        if current.saturating_add(estimated_bytes) > WORKER_MAX_QUEUED_BYTES {
            self.queued_bytes
                .fetch_sub(estimated_bytes, Ordering::SeqCst);
            return Err(ContextError::busy("worker byte queue limit exceeded"));
        }
        let (reply_tx, reply_rx) = mpsc::sync_channel(1);
        let job_gen = self.generation();
        let job: JobFn = Box::new(move |store| {
            let res = f(store);
            if reply_tx.send(res).is_err() {
                tracing::debug!("context worker caller dropped reply channel");
            }
        });
        match tx.try_send(WorkerMessage::Run {
            generation: job_gen,
            estimated_bytes,
            job,
        }) {
            Ok(()) => Ok(reply_rx),
            Err(TrySendError::Full(_)) => {
                self.queued_bytes
                    .fetch_sub(estimated_bytes, Ordering::SeqCst);
                Err(ContextError::busy("worker queue full"))
            }
            Err(TrySendError::Disconnected(_)) => {
                self.queued_bytes
                    .fetch_sub(estimated_bytes, Ordering::SeqCst);
                Err(ContextError::busy("worker disconnected"))
            }
        }
    }

    pub fn shutdown(&mut self) {
        self.shutdown_flag.store(true, Ordering::SeqCst);
        self.cancel_pending();
        if let Some(tx) = self.tx.take() {
            if tx.try_send(WorkerMessage::Shutdown).is_err() {
                tracing::debug!("context worker shutdown channel full or closed; dropping tx");
            }
            drop(tx);
        }
        if let Some(handle) = self.handle.take()
            && handle.join().is_err()
        {
            tracing::debug!("context worker thread panicked on shutdown");
        }
    }
}

impl Drop for ContextWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}
