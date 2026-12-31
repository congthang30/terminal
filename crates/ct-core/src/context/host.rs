use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::context::bootstrap::BootstrapRegistry;
#[cfg(unix)]
use crate::context::bootstrap_ipc::BootstrapIpcServer;
use crate::context::bootstrap_ipc::default_bootstrap_socket_path;
use crate::context::error::ContextError;
use crate::context::identity::{AppRunId, WorkspaceId};
use crate::context::policy::ContextClock;
use crate::context::store::{ContextStore, StoreConfig};
use crate::context::worker::ContextWorker;
use crate::pty::platform_ipc::current_uid;

pub struct SharedContextHost {
    pub(crate) app_run_id: AppRunId,
    pub(crate) socket_path: PathBuf,
    pub(crate) registry: Arc<Mutex<BootstrapRegistry>>,
    #[cfg(unix)]
    ipc_server: Mutex<Option<BootstrapIpcServer>>,
    workers: Mutex<HashMap<WorkspaceId, Arc<ContextWorker>>>,
    enabled_workspaces: Mutex<HashMap<WorkspaceId, PathBuf>>,
}

impl SharedContextHost {
    pub fn new(socket_path: PathBuf) -> Result<Self, ContextError> {
        let app_run_id = AppRunId::generate()?;
        let registry = Arc::new(Mutex::new(BootstrapRegistry::new(
            ContextClock::System,
            current_uid(),
        )));
        Ok(Self {
            app_run_id,
            socket_path,
            registry,
            #[cfg(unix)]
            ipc_server: Mutex::new(None),
            workers: Mutex::new(HashMap::new()),
            enabled_workspaces: Mutex::new(HashMap::new()),
        })
    }

    pub fn default_location() -> Result<Self, ContextError> {
        Self::new(default_bootstrap_socket_path()?)
    }

    pub fn app_run_id(&self) -> &AppRunId {
        &self.app_run_id
    }

    pub fn socket_path(&self) -> &Path {
        &self.socket_path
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
        if guard.is_none() {
            let srv =
                BootstrapIpcServer::start(self.socket_path.clone(), Arc::clone(&self.registry))?;
            *guard = Some(srv);
        }
        Ok(())
    }

    #[cfg(not(unix))]
    pub fn ensure_ipc_started(&self) -> Result<(), ContextError> {
        Ok(())
    }

    #[cfg(unix)]
    pub fn is_ipc_running(&self) -> bool {
        self.ipc_server.lock().is_ok_and(|g| g.is_some())
    }

    #[cfg(not(unix))]
    pub fn is_ipc_running(&self) -> bool {
        false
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
        self.ensure_ipc_started()?;
        let ws = self.run_on_workspace(workspace_id, db_path, 256, |store| {
            store.set_workspace_enabled(true)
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
        if let Ok(mut guard) = self.workers.lock() {
            guard.remove(workspace_id);
        }
    }

    #[cfg(unix)]
    pub fn stop_ipc(&self) {
        if let Ok(mut guard) = self.ipc_server.lock()
            && let Some(mut srv) = guard.take()
        {
            srv.stop();
        }
    }

    #[cfg(not(unix))]
    pub fn stop_ipc(&self) {}

    pub fn shutdown(&self) {
        if let Ok(mut map) = self.enabled_workspaces.lock() {
            map.clear();
        }
        if let Ok(mut guard) = self.workers.lock() {
            guard.clear();
        }
        self.stop_ipc();
    }
}

impl Drop for SharedContextHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}
