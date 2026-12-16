use std::sync::{Arc, Mutex};

use crate::pty::PtyManager;

pub struct AppState {
    pub pty_manager: Arc<Mutex<PtyManager>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            pty_manager: Arc::new(Mutex::new(PtyManager::new())),
        }
    }
}
