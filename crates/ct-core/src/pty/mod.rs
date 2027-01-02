pub mod platform;
pub mod platform_ipc;
pub mod session;
mod shell;
mod workers;

#[cfg(test)]
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
#[cfg(test)]
use crate::pty::session::PtySession;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PaneId(String);

impl PaneId {
    pub fn parse(raw: String) -> Result<Self, AppError> {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.len() > 64 {
            return Err(AppError::Validation(
                "paneId must be 1..64 non-empty characters".to_string(),
            ));
        }
        Ok(Self(trimmed.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn generated(prefix: &str, seq: u64) -> Self {
        let safe_prefix = if prefix.trim().is_empty() {
            "pane"
        } else {
            prefix.trim()
        };
        Self(format!("{safe_prefix}-{seq}"))
    }
}

pub struct PtySpawnParams {
    pub pane_id: PaneId,
    pub cols: u16,
    pub rows: u16,
    pub cwd: Option<String>,
    pub shell: Option<String>,
    pub startup_cmd: Option<String>,
}

pub trait PtyEventSink: Send + Sync + 'static {
    fn send_output(&self, bytes: Vec<u8>) -> bool;
    fn send_exit(&self, pane_id: &PaneId, exit_code: Option<u32>);
}

#[cfg(test)]
#[derive(Default)]
pub struct PtyManager {
    sessions: HashMap<PaneId, PtySession>,
}

#[cfg(test)]
impl PtyManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn write(&mut self, pane_id: &PaneId, bytes: &[u8]) -> Result<(), AppError> {
        let session = self
            .sessions
            .get_mut(pane_id)
            .ok_or_else(|| AppError::PtyNotFound(pane_id.as_str().to_string()))?;
        session.write(bytes)
    }

    pub fn resize(&mut self, pane_id: &PaneId, cols: u16, rows: u16) -> Result<(), AppError> {
        let session = self
            .sessions
            .get_mut(pane_id)
            .ok_or_else(|| AppError::PtyNotFound(pane_id.as_str().to_string()))?;
        session.resize(cols, rows)
    }

    pub fn take_session(&mut self, pane_id: &PaneId) -> Option<PtySession> {
        self.sessions.remove(pane_id)
    }

    pub fn insert_session(&mut self, pane_id: PaneId, session: PtySession) -> Option<PtySession> {
        self.sessions.insert(pane_id, session)
    }

    pub fn take_all(&mut self) -> Vec<PtySession> {
        self.sessions.drain().map(|(_, s)| s).collect()
    }

    pub fn busy_pane_ids(&self, filter: Option<&[PaneId]>) -> Vec<String> {
        self.sessions
            .iter()
            .filter(|(id, session)| {
                let is_included = filter.is_none_or(|ids| ids.contains(id));
                is_included && session.has_foreground_job()
            })
            .map(|(id, _)| id.as_str().to_string())
            .collect()
    }

    pub fn current_cwd(&self, pane_id: &PaneId) -> Option<String> {
        self.sessions.get(pane_id)?.current_cwd()
    }

    pub fn spawn<S: PtyEventSink>(
        &mut self,
        params: PtySpawnParams,
        sink: S,
    ) -> Result<u32, AppError> {
        let pane_id = params.pane_id.clone();
        if let Some(previous) = self.take_session(&pane_id) {
            previous.terminate();
        }
        let session = PtySession::spawn(params, sink)?;
        let pid = session.pid();
        self.insert_session(pane_id, session);
        Ok(pid)
    }

    pub fn kill(&mut self, pane_id: &PaneId) -> Result<(), AppError> {
        let session = self
            .take_session(pane_id)
            .ok_or_else(|| AppError::PtyNotFound(pane_id.as_str().to_string()))?;
        session.terminate();
        Ok(())
    }

    pub fn kill_all(&mut self) {
        for session in self.take_all() {
            session.terminate();
        }
    }
}

#[cfg(test)]
mod tests;
