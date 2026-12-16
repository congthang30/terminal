use std::sync::{Arc, Mutex, RwLock};

use crate::config::AppConfig;
use crate::pty::PtyManager;
use crate::sysstats::SysStatsHandle;

pub struct AppState {
    pub pty_manager: Arc<Mutex<PtyManager>>,
    pub sysstats: Arc<Mutex<SysStatsHandle>>,
    pub config: Arc<RwLock<AppConfig>>,
}

impl AppState {
    pub fn new(initial_config: AppConfig) -> Self {
        Self {
            pty_manager: Arc::new(Mutex::new(PtyManager::new())),
            sysstats: Arc::new(Mutex::new(SysStatsHandle::new())),
            config: Arc::new(RwLock::new(initial_config)),
        }
    }
}
