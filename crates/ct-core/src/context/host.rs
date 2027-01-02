use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::context::bootstrap::{BootstrapRegistry, PaneGrantOwnership};
use crate::context::bootstrap_discovery::instance_socket_path_for;
#[cfg(unix)]
use crate::context::bootstrap_discovery::{register_host_endpoint, unregister_host_endpoint};
#[cfg(unix)]
use crate::context::bootstrap_ipc::BootstrapIpcServer;
use crate::context::bootstrap_ipc::default_bootstrap_socket_path;
use crate::context::error::ContextError;
use crate::context::identity::{AppRunId, SessionId, WorkspaceId};
use crate::context::policy::ContextClock;
use crate::context::store::{ContextStore, StoreConfig};
use crate::context::worker::ContextWorker;
use crate::pty::platform_ipc::current_uid;

pub struct SharedStateRuntime {
    pub(crate) app_run_id: AppRunId,
    pub(crate) base_socket_path: PathBuf,
    pub(crate) instance_socket_path: PathBuf,
    pub(crate) registry: Arc<Mutex<BootstrapRegistry>>,
    #[cfg(unix)]
    ipc_server: Mutex<Option<BootstrapIpcServer>>,
    pub(crate) ipc_running: Arc<AtomicBool>,
    pub(crate) mcp_enabled: AtomicBool,
    pub(crate) lifecycle_lock: Mutex<()>,
    pub(crate) binding_lock: Mutex<()>,
    pub(crate) workers: Mutex<HashMap<WorkspaceId, Arc<ContextWorker>>>,
    pub(crate) enabled_workspaces: Mutex<HashMap<WorkspaceId, PathBuf>>,
    pub(crate) mcp_enabled_workspaces: Mutex<HashSet<WorkspaceId>>,
    pub(crate) managed_sessions: Mutex<HashMap<String, ManagedSessionRecord>>,
    pub(crate) pending_revocations: Mutex<Vec<PendingGrantRevocation>>,
}

#[derive(Clone)]
pub(crate) struct PendingGrantRevocation {
    pub(crate) pane_id: Option<String>,
    pub(crate) ownership: PaneGrantOwnership,
}

pub(crate) struct ManagedSessionRecord {
    pub(crate) workspace_id: WorkspaceId,
    pub(crate) db_path: PathBuf,
    pub(crate) session_id: SessionId,
}

impl SharedStateRuntime {
    pub fn new(base_socket_path: PathBuf) -> Result<Self, ContextError> {
        let app_run_id = AppRunId::generate()?;
        let instance_socket_path = instance_socket_path_for(&base_socket_path, &app_run_id);
        let registry = Arc::new(Mutex::new(BootstrapRegistry::new(
            ContextClock::System,
            current_uid(),
        )));
        Ok(Self {
            app_run_id,
            base_socket_path,
            instance_socket_path,
            registry,
            #[cfg(unix)]
            ipc_server: Mutex::new(None),
            ipc_running: Arc::new(AtomicBool::new(false)),
            mcp_enabled: AtomicBool::new(true),
            lifecycle_lock: Mutex::new(()),
            binding_lock: Mutex::new(()),
            workers: Mutex::new(HashMap::new()),
            enabled_workspaces: Mutex::new(HashMap::new()),
            mcp_enabled_workspaces: Mutex::new(HashSet::new()),
            managed_sessions: Mutex::new(HashMap::new()),
            pending_revocations: Mutex::new(Vec::new()),
        })
    }

    pub fn default_location() -> Result<Self, ContextError> {
        Self::new_with_config(
            default_bootstrap_socket_path()?,
            crate::context::host_health::RuntimeConfig::default(),
        )
    }

    pub fn app_run_id(&self) -> &AppRunId {
        &self.app_run_id
    }

    pub fn socket_path(&self) -> &Path {
        &self.instance_socket_path
    }

    pub fn base_socket_path(&self) -> &Path {
        &self.base_socket_path
    }

    pub fn registry(&self) -> Arc<Mutex<BootstrapRegistry>> {
        Arc::clone(&self.registry)
    }

    #[cfg(unix)]
    pub fn ensure_ipc_started(&self) -> Result<(), ContextError> {
        let mut guard = self
            .ipc_server
            .lock()
            .map_err(|_| ContextError::busy("ipc lock poisoned"))?;
        if !self.is_mcp_enabled() {
            return Err(ContextError::denied("MCP adapter is disabled"));
        }
        if guard.is_some() && !self.ipc_running.load(Ordering::Acquire) {
            if let Some(mut dead) = guard.take() {
                dead.stop();
            }
            unregister_host_endpoint(
                &self.base_socket_path,
                &self.instance_socket_path,
                &self.app_run_id,
            );
        }
        if guard.is_none() {
            let srv = BootstrapIpcServer::start_with_liveness(
                self.instance_socket_path.clone(),
                Arc::clone(&self.registry),
                Arc::clone(&self.ipc_running),
            )?;
            if let Err(err) = register_host_endpoint(
                &self.base_socket_path,
                &self.instance_socket_path,
                &self.app_run_id,
            ) {
                let mut s = srv;
                s.stop();
                return Err(err);
            }
            *guard = Some(srv);
        }
        Ok(())
    }

    #[cfg(not(unix))]
    pub fn ensure_ipc_started(&self) -> Result<(), ContextError> {
        if !self.is_mcp_enabled() {
            return Err(ContextError::denied("MCP adapter is disabled"));
        }
        Ok(())
    }

    pub fn new_with_config(
        base_socket_path: PathBuf,
        config: crate::context::host_health::RuntimeConfig,
    ) -> Result<Self, ContextError> {
        let rt = Self::new(base_socket_path)?;
        rt.mcp_enabled.store(config.mcp_enabled, Ordering::Release);
        Ok(rt)
    }

    pub fn workspace_worker(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
    ) -> Result<Arc<ContextWorker>, ContextError> {
        let mut guard = self
            .workers
            .lock()
            .map_err(|_| ContextError::busy("worker map lock poisoned"))?;
        if let Some(existing) = guard.get(workspace_id) {
            return Ok(Arc::clone(existing));
        }
        let worker = Arc::new(ContextWorker::spawn(
            db_path.to_path_buf(),
            StoreConfig::for_app(workspace_id.clone()),
        )?);
        guard.insert(workspace_id.clone(), Arc::clone(&worker));
        Ok(worker)
    }

    pub fn run_on_workspace<T, F>(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
        estimated_bytes: usize,
        f: F,
    ) -> Result<T, ContextError>
    where
        T: Send + 'static,
        F: FnOnce(&mut ContextStore) -> Result<T, ContextError> + Send + 'static,
    {
        let worker = self.workspace_worker(workspace_id, db_path)?;
        let rx = worker.try_submit(estimated_bytes, f)?;
        rx.recv()
            .map_err(|_| ContextError::busy("workspace worker cancelled or dropped"))?
    }

    pub fn enable_workspace(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
    ) -> Result<i64, ContextError> {
        let _lc = self
            .lifecycle_lock
            .lock()
            .map_err(|_| ContextError::busy("lifecycle lock poisoned"))?;
        if self.is_mcp_enabled() {
            self.ensure_ipc_started()?;
        }
        let ws = self.run_on_workspace(workspace_id, db_path, 256, |store| {
            let ws = store.set_workspace_enabled(true)?;
            let now = store.now_ms();
            if let Err(err) =
                store.cleanup_orphan_sessions(now.saturating_sub(24 * 3600 * 1000), now)
            {
                tracing::debug!(error = %err, "orphan session cleanup skipped");
            }
            if let Err(err) = store.expire_stale_file_claims(now) {
                tracing::debug!(error = %err, "stale file claim expiration skipped");
            }
            Ok(ws)
        })?;
        if let Ok(mut map) = self.enabled_workspaces.lock() {
            map.insert(workspace_id.clone(), db_path.to_path_buf());
        }
        Ok(ws.current_revision)
    }

    pub fn disable_workspace(
        &self,
        workspace_id: &WorkspaceId,
        db_path: &Path,
    ) -> Result<i64, ContextError> {
        let _lc = self
            .lifecycle_lock
            .lock()
            .map_err(|_| ContextError::busy("lifecycle lock poisoned"))?;
        let ws = self.run_on_workspace(workspace_id, db_path, 256, |store| {
            store.set_workspace_enabled(false)
        })?;
        if let Ok(mut reg) = self.registry.lock() {
            reg.revoke_workspace_connections(workspace_id);
        }
        if let Ok(mut map) = self.enabled_workspaces.lock() {
            map.remove(workspace_id);
        }
        self.stop_workspace_worker(workspace_id);
        let should_stop_ipc = self.enabled_workspaces.lock().is_ok_and(|m| m.is_empty());
        if should_stop_ipc {
            self.stop_ipc();
        }
        Ok(ws.current_revision)
    }

    pub fn stop_workspace_worker(&self, workspace_id: &WorkspaceId) {
        let dropped = self
            .workers
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(workspace_id));
        drop(dropped);
    }

    #[cfg(unix)]
    pub fn stop_ipc(&self) {
        self.ipc_running.store(false, Ordering::Release);
        let srv = self.ipc_server.lock().ok().and_then(|mut g| g.take());
        if let Some(mut s) = srv {
            s.stop();
        }
        unregister_host_endpoint(
            &self.base_socket_path,
            &self.instance_socket_path,
            &self.app_run_id,
        );
    }

    #[cfg(not(unix))]
    pub fn stop_ipc(&self) {}

    pub fn shutdown(&self) {
        self.end_managed_sessions_by_prefix(None);
        if let Ok(mut map) = self.enabled_workspaces.lock() {
            map.clear();
        }
        let dropped: Vec<Arc<ContextWorker>> = self
            .workers
            .lock()
            .map(|mut g| g.drain().map(|(_, w)| w).collect())
            .unwrap_or_default();
        drop(dropped);
        self.stop_ipc();
    }
}

impl Drop for SharedStateRuntime {
    fn drop(&mut self) {
        self.shutdown();
    }
}
