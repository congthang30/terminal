use std::thread;
use std::time::{Duration, Instant};

const GRACE_PERIOD: Duration = Duration::from_millis(200);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

#[cfg(unix)]
pub fn shell_process_group(shell_pid: u32) -> Option<i32> {
    let pid = i32::try_from(shell_pid).ok()?;
    if pid <= 0 {
        return None;
    }
    // SAFETY: `getpgid` is an async-signal-safe POSIX syscall that only queries kernel state.
    let pgid = unsafe { libc::getpgid(pid) };
    if pgid > 0 { Some(pgid) } else { None }
}

#[cfg(not(unix))]
pub fn shell_process_group(_shell_pid: u32) -> Option<i32> {
    None
}

#[cfg(unix)]
pub fn has_foreground_child(foreground_pgid: Option<i32>, shell_pid: u32) -> bool {
    let Some(fg_pgid) = foreground_pgid else {
        return false;
    };
    let Some(shell_pgid) = shell_process_group(shell_pid) else {
        return false;
    };
    fg_pgid > 0 && fg_pgid != shell_pgid
}

#[cfg(not(unix))]
pub fn has_foreground_child(_foreground_pgid: Option<i32>, _shell_pid: u32) -> bool {
    false
}

#[cfg(unix)]
pub fn terminate_process_groups(shell_pid: u32, foreground_pgid: Option<i32>) {
    let mut groups: Vec<i32> = Vec::with_capacity(2);
    if let Some(fg_pgid) = foreground_pgid
        && fg_pgid > 0
    {
        groups.push(fg_pgid);
    }
    if let Some(shell_pgid) = shell_process_group(shell_pid)
        && !groups.contains(&shell_pgid)
    {
        groups.push(shell_pgid);
    }
    if groups.is_empty() {
        return;
    }

    for &pgid in &groups {
        send_group_signal(pgid, libc::SIGTERM);
    }

    let deadline = Instant::now() + GRACE_PERIOD;
    while Instant::now() < deadline {
        if groups.iter().all(|&pgid| !is_group_alive(pgid)) {
            return;
        }
        thread::sleep(POLL_INTERVAL);
    }

    for &pgid in &groups {
        if is_group_alive(pgid) {
            send_group_signal(pgid, libc::SIGKILL);
        }
    }
}

#[cfg(not(unix))]
pub fn terminate_process_groups(_shell_pid: u32, _foreground_pgid: Option<i32>) {}

#[cfg(unix)]
fn send_group_signal(pgid: i32, signal: i32) {
    // SAFETY: `pgid` is verified > 0 so `-pgid` targets only that process group, never PID -1.
    let _ = unsafe { libc::kill(-pgid, signal) };
}

#[cfg(unix)]
fn is_group_alive(pgid: i32) -> bool {
    // SAFETY: Signal 0 only checks whether any process remains in group `pgid`.
    let result = unsafe { libc::kill(-pgid, 0) };
    if result == 0 {
        return true;
    }
    let last_err = std::io::Error::last_os_error();
    last_err.raw_os_error() == Some(libc::EPERM)
}
