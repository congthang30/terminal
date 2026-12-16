use std::process::Command;
use std::sync::{Arc, Mutex, mpsc};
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

fn spawn_bash(manager: &mut PtyManager, pane_id: &PaneId, sink: TestSink) -> u32 {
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
        .unwrap()
}

#[test]
fn pty_spawn_resize_stty_and_exit_code() {
    let mut manager = PtyManager::new();
    let pane_id = PaneId::parse("pane-test-1".to_string()).unwrap();
    let (sink, state) = TestSink::new();

    let pid = spawn_bash(&mut manager, &pane_id, sink);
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
    spawn_bash(&mut manager, &pane_id, sink);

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
fn pty_kill_does_not_hang_when_detached_process_holds_slave_fd() {
    let mut manager = PtyManager::new();
    let pane_id = PaneId::parse("pane-test-detached".to_string()).unwrap();
    let (sink, state) = TestSink::new();
    spawn_bash(&mut manager, &pane_id, sink);

    let marker = "12.9876";
    let cmd = format!("setsid -f sleep {marker} && echo DETACHED_READY\n");
    manager.write(&pane_id, cmd.as_bytes()).unwrap();
    let out = wait_for_output(&state.output, "DETACHED_READY", Duration::from_secs(4));
    assert!(out.contains("DETACHED_READY"));
    thread::sleep(Duration::from_millis(100));

    let (done_tx, done_rx) = mpsc::channel();
    let pane_clone = pane_id.clone();
    thread::spawn(move || {
        let result = manager.kill(&pane_clone);
        drop(done_tx.send(result));
    });

    let completed = done_rx.recv_timeout(Duration::from_secs(2));
    drop(
        Command::new("pkill")
            .args(["-9", "-f", &format!("sleep {marker}")])
            .status(),
    );
    assert!(
        completed.is_ok(),
        "pty kill hung while detached descendant held slave PTY fd"
    );
    assert!(completed.unwrap().is_ok());
}

#[test]
fn pty_handles_high_throughput_burst_with_batching() {
    let mut manager = PtyManager::new();
    let pane_id = PaneId::parse("pane-test-flood".to_string()).unwrap();
    let (sink, state) = TestSink::new();
    spawn_bash(&mut manager, &pane_id, sink);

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

#[cfg(target_os = "linux")]
#[test]
fn pty_reports_live_cwd_after_cd() {
    let mut manager = PtyManager::new();
    let pane_id = PaneId::parse("pane-test-cwd".to_string()).unwrap();
    let (sink, state) = TestSink::new();
    spawn_bash(&mut manager, &pane_id, sink);

    manager
        .write(&pane_id, b"cd /tmp && printf 'CWD_%s\\n' READY\n")
        .unwrap();
    let out = wait_for_output(&state.output, "CWD_READY", Duration::from_secs(4));
    assert!(out.contains("CWD_READY"));

    assert_eq!(manager.current_cwd(&pane_id), Some("/tmp".to_string()));
    manager.kill_all();
}

#[test]
fn signal_process_term_rejects_system_pids() {
    assert!(platform::signal_process_term(0).is_err());
    assert!(platform::signal_process_term(1).is_err());
}
