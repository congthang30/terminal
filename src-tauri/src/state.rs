use std::sync::{Arc, Mutex};

use crate::pty::PtyManager;
use crate::sysstats::SysStatsHandle;

pub struct AppState {
    pub pty_manager: Arc<Mutex<PtyManager>>,
    pub sysstats: Arc<Mutex<SysStatsHandle>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            pty_manager: Arc::new(Mutex::new(PtyManager::new())),
            sysstats: Arc::new(Mutex::new(SysStatsHandle::new())),
        }
    }
}
