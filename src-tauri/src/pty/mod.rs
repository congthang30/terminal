pub mod platform;
pub mod session;

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::error::AppError;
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

#[derive(Default)]
pub struct PtyManager {
    sessions: HashMap<PaneId, PtySession>,
}

impl PtyManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn spawn<S: PtyEventSink>(
        &mut self,
        params: PtySpawnParams,
        sink: S,
    ) -> Result<u32, AppError> {
        let pane_id = params.pane_id.clone();
        if let Some(previous) = self.sessions.remove(&pane_id) {
            previous.terminate();
        }
        let session = PtySession::spawn(params, sink)?;
        let pid = session.pid();
        self.sessions.insert(pane_id, session);
        Ok(pid)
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

    pub fn kill(&mut self, pane_id: &PaneId) -> Result<(), AppError> {
        let session = self
            .sessions
            .remove(pane_id)
            .ok_or_else(|| AppError::PtyNotFound(pane_id.as_str().to_string()))?;
        session.terminate();
        Ok(())
    }

    pub fn kill_all(&mut self) {
        let drained: Vec<PtySession> = self.sessions.drain().map(|(_, s)| s).collect();
        for session in drained {
            session.terminate();
        }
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
}

#[cfg(test)]
mod tests {
    use std::process::Command;
    use std::sync::{Arc, Mutex};
    use std::thread;
    use std::time::{Duration, Instant};

    use super::*;

    struct TestSinkState {
        output: Arc<Mutex<Vec<u8>>>,
        exit_code: Arc<Mutex<Option<Option<u32>>>>,
        batch_count: Arc<Mutex<usize>>,
    }

    struct TestSink {
        output: Arc<Mutex<Vec<u8>>>,
        exit_code: Arc<Mutex<Option<Option<u32>>>>,
        batch_count: Arc<Mutex<usize>>,
    }

    impl TestSink {
        fn new() -> (Self, TestSinkState) {
            let output = Arc::new(Mutex::new(Vec::new()));
            let exit_code = Arc::new(Mutex::new(None));
            let batch_count = Arc::new(Mutex::new(0));
            (
                Self {
                    output: Arc::clone(&output),
                    exit_code: Arc::clone(&exit_code),
                    batch_count: Arc::clone(&batch_count),
                },
                TestSinkState {
                    output,
                    exit_code,
                    batch_count,
                },
            )
        }
    }

    impl PtyEventSink for TestSink {
        fn send_output(&self, bytes: Vec<u8>) -> bool {
            self.output.lock().unwrap().extend_from_slice(&bytes);
            *self.batch_count.lock().unwrap() += 1;
            true
        }

        fn send_exit(&self, _pane_id: &PaneId, exit_code: Option<u32>) {
            *self.exit_code.lock().unwrap() = Some(exit_code);
        }
    }

    fn wait_for_output(buffer: &Arc<Mutex<Vec<u8>>>, needle: &str, timeout: Duration) -> String {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let text = String::from_utf8_lossy(&buffer.lock().unwrap()).into_owned();
            if text.contains(needle) {
                return text;
            }
            thread::sleep(Duration::from_millis(25));
        }
        String::from_utf8_lossy(&buffer.lock().unwrap()).into_owned()
    }

    #[test]
    fn pty_spawn_resize_stty_and_exit_code() {
        let mut manager = PtyManager::new();
        let pane_id = PaneId::parse("pane-test-1".to_string()).unwrap();
        let (sink, state) = TestSink::new();

        let pid = manager
            .spawn(
                PtySpawnParams {
                    pane_id: pane_id.clone(),
                    cols: 80,
                    rows: 24,
                    cwd: None,
                    shell: Some("/bin/bash".to_string()),
                    startup_cmd: None,
                },
                sink,
            )
            .unwrap();
        assert!(pid > 0);

        manager.resize(&pane_id, 111, 33).unwrap();
        manager.write(&pane_id, b"stty size\n").unwrap();
        let text = wait_for_output(&state.output, "33 111", Duration::from_secs(4));
        assert!(
            text.contains("33 111"),
            "expected stty size '33 111', got: {text}"
        );

        manager.write(&pane_id, b"exit 42\n").unwrap();
        let deadline = Instant::now() + Duration::from_secs(4);
        while Instant::now() < deadline && state.exit_code.lock().unwrap().is_none() {
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(*state.exit_code.lock().unwrap(), Some(Some(42)));
        manager.kill_all();
    }

    #[test]
    fn pty_kill_reaps_foreground_process_group_with_zero_orphans() {
        let mut manager = PtyManager::new();
        let pane_id = PaneId::parse("pane-test-kill".to_string()).unwrap();
        let (sink, state) = TestSink::new();

        manager
            .spawn(
                PtySpawnParams {
                    pane_id: pane_id.clone(),
                    cols: 80,
                    rows: 24,
                    cwd: None,
                    shell: Some("/bin/bash".to_string()),
                    startup_cmd: None,
                },
                sink,
            )
            .unwrap();

        let marker = "297.4321";
        let cmd = format!("echo READY_KILL && sleep {marker}\n");
        manager.write(&pane_id, cmd.as_bytes()).unwrap();
        let out = wait_for_output(&state.output, "READY_KILL", Duration::from_secs(4));
        assert!(out.contains("READY_KILL"));

        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline && manager.busy_pane_ids(None).is_empty() {
            thread::sleep(Duration::from_millis(25));
        }
        assert_eq!(manager.busy_pane_ids(None), vec!["pane-test-kill"]);

        manager.kill(&pane_id).unwrap();
        assert_eq!(
            *state.exit_code.lock().unwrap(),
            None,
            "intentional kill must not emit stale pty:exit event"
        );

        let pgrep = Command::new("pgrep")
            .args(["-f", &format!("sleep {marker}")])
            .output()
            .unwrap();
        assert!(
            !pgrep.status.success(),
            "orphan sleep process survived kill: {:?}",
            String::from_utf8_lossy(&pgrep.stdout)
        );
    }

    #[test]
    fn pty_handles_high_throughput_burst_with_batching() {
        let mut manager = PtyManager::new();
        let pane_id = PaneId::parse("pane-test-flood".to_string()).unwrap();
        let (sink, state) = TestSink::new();

        manager
            .spawn(
                PtySpawnParams {
                    pane_id: pane_id.clone(),
                    cols: 80,
                    rows: 24,
                    cwd: None,
                    shell: Some("/bin/bash".to_string()),
                    startup_cmd: None,
                },
                sink,
            )
            .unwrap();

        manager
            .write(&pane_id, b"yes | head -n 50000; echo FLOOD_DONE\n")
            .unwrap();
        let out = wait_for_output(&state.output, "FLOOD_DONE", Duration::from_secs(6));
        assert!(out.contains("FLOOD_DONE"));
        let batches = *state.batch_count.lock().unwrap();
        assert!(
            batches > 0 && batches < 5_000,
            "unexpected batch count: {batches}"
        );
        manager.kill_all();
    }
}
