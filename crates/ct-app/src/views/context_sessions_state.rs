use std::sync::Arc;

use ct_core::context::{ContextSessionId, ContextSessionRecord};

pub type AutoCleanDaysCallback = Arc<dyn Fn(u32, &mut gpui::App) + Send + Sync>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextSessionUiRow {
    pub record: ContextSessionRecord,
    pub storage_bytes: u64,
    pub in_use_count: usize,
}

#[derive(Debug, Clone)]
pub struct ContextSessionsState {
    pub selected_session_id: Option<ContextSessionId>,
    pub rows: Vec<ContextSessionUiRow>,
    pub auto_clean_days: u32,
    pub pending_delete_id: Option<ContextSessionId>,
}

impl ContextSessionsState {
    pub fn new(auto_clean_days: u32) -> Self {
        Self {
            selected_session_id: None,
            rows: Vec::new(),
            auto_clean_days,
            pending_delete_id: None,
        }
    }

    pub fn clear_workspace_rows(&mut self) {
        self.selected_session_id = None;
        self.rows.clear();
        self.pending_delete_id = None;
    }
}

pub fn format_last_active(last_active_ms: i64) -> String {
    let now_ms = ct_core::context::ContextClock::System.now_ms();
    let diff_secs = now_ms.saturating_sub(last_active_ms).max(0) / 1000;
    if diff_secs < 60 {
        "just now".into()
    } else if diff_secs < 3600 {
        format!("{}m ago", diff_secs / 60)
    } else if diff_secs < 86_400 {
        format!("{}h ago", diff_secs / 3600)
    } else {
        format!("{}d ago", diff_secs / 86_400)
    }
}
