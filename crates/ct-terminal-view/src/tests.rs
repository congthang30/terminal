use std::time::{Duration, Instant};

use crate::{PaneId, TerminalLaunchConfig, TerminalSession};

#[test]
fn enqueue_write_respects_fifo_and_ignores_exited_state() {
    let launch = TerminalLaunchConfig {
        pane_id: PaneId::parse("pane-fifo-test".to_string()).unwrap(),
        cwd: None,
        shell: Some("/bin/bash".to_string()),
        startup_cmd: None,
    };
    let mut session = TerminalSession::spawn(launch, 80, 24);
    assert!(
        session
            .enqueue_write(b"printf 'ONE_TWO'\n".to_vec())
            .unwrap()
    );
    assert!(session.enqueue_write(b"exit 7\n".to_vec()).unwrap());

    let deadline = Instant::now() + Duration::from_secs(4);
    let mut saw_exit = None;
    while Instant::now() < deadline && saw_exit.is_none() {
        let drain = session.drain_frame();
        if let Some(code) = drain.exited {
            saw_exit = Some(code);
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(saw_exit, Some(Some(7)));
    assert!(session.is_exited());
    assert!(session.has_error());
    assert_eq!(
        session.exit_banner_text().as_deref(),
        Some("[exited: code 7] — Enter to restart")
    );
    // Audit fix #3: Shift+Enter (and any write) must be a no-op once exited.
    assert!(!session.enqueue_write(b"\x1b\r".to_vec()).unwrap());
    session.terminate_sync();
}
