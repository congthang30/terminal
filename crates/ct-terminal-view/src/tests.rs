use std::time::{Duration, Instant};

use alacritty_terminal::grid::Scroll;
use alacritty_terminal::index::Side;
use alacritty_terminal::selection::SelectionType;

use crate::session::TerminalSession;
use crate::{PaneId, TerminalLaunchConfig, TerminalPalette};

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

#[test]
fn hovered_url_underlines_and_scrollback_hides_offscreen_cursor() {
    let launch = TerminalLaunchConfig {
        pane_id: PaneId::parse("pane-ux-test".to_string()).unwrap(),
        cwd: None,
        shell: Some("/bin/bash".to_string()),
        startup_cmd: Some(
            "printf 'open https://example.com/test now\\n'; seq 1 40; exit 0".to_string(),
        ),
    };
    let mut session = TerminalSession::spawn(launch, 80, 10);
    let deadline = Instant::now() + Duration::from_secs(4);
    while Instant::now() < deadline && !session.is_exited() {
        session.drain_frame();
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(session.is_exited());

    let palette = TerminalPalette::default();
    let bottom_snap = session.snapshot(&palette, None);
    assert!(bottom_snap.cursor_visible);
    assert!(bottom_snap.history_size > 0);

    session.scroll_display(Scroll::Top);
    let scrolled_snap = session.snapshot(&palette, None);
    assert!(scrolled_snap.display_offset > 0);
    assert!(!scrolled_snap.cursor_visible);

    let url_row = scrolled_snap
        .lines
        .iter()
        .find(|line| line.text.contains("https://example.com/test"))
        .map(|line| line.row)
        .expect("URL line should be visible at top of scrollback");
    let url_col = scrolled_snap.lines[url_row]
        .text
        .find("https://example.com/test")
        .expect("URL column");

    let link = session
        .hovered_link_at(url_col + 2, url_row)
        .expect("hovered link should be detected");
    assert_eq!(link.uri, "https://example.com/test");

    let unhovered = session.snapshot(&palette, None);
    assert!(
        unhovered.lines[url_row]
            .spans
            .iter()
            .all(|span| !span.underline)
    );

    let hovered = session.snapshot(&palette, Some(&link));
    assert!(
        hovered.lines[url_row]
            .spans
            .iter()
            .any(|span| span.underline)
    );

    session.start_selection(url_col, url_row, Side::Left, SelectionType::Simple);
    assert_eq!(session.selected_text(), None);
    session.update_selection(url_col + 4, url_row, Side::Right);
    assert_eq!(session.selected_text().as_deref(), Some("https"));

    session.terminate_sync();
}
