#[cfg(unix)]
use std::fs::File;
#[cfg(unix)]
use std::io;
#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::thread;
use std::time::{Duration, Instant};

const GRACE_PERIOD: Duration = Duration::from_millis(200);
const POLL_INTERVAL: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadWait {
    Readable,
    Stopped,
    Closed,
}

#[cfg(unix)]
pub struct StopSignal {
    write_fd: OwnedFd,
}

#[cfg(unix)]
pub struct StopWatcher {
    read_fd: OwnedFd,
}

#[cfg(unix)]
impl StopSignal {
    pub fn trigger(&self) {
        let byte = [1u8; 1];
        // SAFETY: `write_fd` is a valid non-blocking pipe owned by `StopSignal`.
        unsafe {
            libc::write(self.write_fd.as_raw_fd(), byte.as_ptr().cast(), byte.len());
        }
    }
}

#[cfg(unix)]
pub fn create_stop_channel() -> io::Result<(StopSignal, StopWatcher)> {
    let mut fds = [0i32; 2];
    // SAFETY: `fds` is a valid 2-element array for `pipe`.
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `pipe` succeeded and returned two freshly owned file descriptors.
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    // SAFETY: `pipe` succeeded and returned two freshly owned file descriptors.
    let write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
    configure_pipe_fd(read_fd.as_raw_fd())?;
    configure_pipe_fd(write_fd.as_raw_fd())?;
    Ok((StopSignal { write_fd }, StopWatcher { read_fd }))
}

#[cfg(unix)]
fn configure_pipe_fd(fd: RawFd) -> io::Result<()> {
    // SAFETY: `fd` is an open pipe descriptor owned by caller.
    if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } == -1 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fd` is an open pipe descriptor owned by caller.
    if unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) } == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(unix)]
pub fn clone_master_reader(master_fd: Option<RawFd>) -> io::Result<File> {
    let raw_fd = master_fd
        .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "PTY master has no raw fd"))?;
    // SAFETY: `raw_fd` is a valid open descriptor borrowed from `MasterPty`.
    let dup_fd = unsafe { libc::fcntl(raw_fd, libc::F_DUPFD_CLOEXEC, 0) };
    if dup_fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `dup_fd` is a freshly duplicated descriptor owned exclusively by this `File`.
    Ok(unsafe { File::from_raw_fd(dup_fd) })
}

#[cfg(unix)]
pub fn wait_readable_or_stop(master_fd: RawFd, stop: &StopWatcher) -> ReadWait {
    let mut poll_fds = [
        libc::pollfd {
            fd: master_fd,
            events: libc::POLLIN,
            revents: 0,
        },
        libc::pollfd {
            fd: stop.read_fd.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        },
    ];
    loop {
        // SAFETY: `poll_fds` is a valid 2-element array of open file descriptors.
        let rc = unsafe { libc::poll(poll_fds.as_mut_ptr(), 2, -1) };
        if rc < 0 {
            if io::Error::last_os_error().kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return ReadWait::Closed;
        }
        if poll_fds[1].revents != 0 {
            return ReadWait::Stopped;
        }
        let master_revents = poll_fds[0].revents;
        if (master_revents & libc::POLLIN) != 0 {
            return ReadWait::Readable;
        }
        if (master_revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0 {
            return ReadWait::Closed;
        }
    }
}

#[cfg(not(unix))]
pub struct StopSignal;

#[cfg(not(unix))]
pub struct StopWatcher;

#[cfg(not(unix))]
impl StopSignal {
    pub fn trigger(&self) {}
}

#[cfg(not(unix))]
pub fn create_stop_channel() -> std::io::Result<(StopSignal, StopWatcher)> {
    Ok((StopSignal, StopWatcher))
}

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

#[cfg(target_os = "linux")]
pub fn process_cwd(shell_pid: u32, foreground_pgid: Option<i32>) -> Option<String> {
    if let Some(pgid) = foreground_pgid
        && let Ok(fg_pid) = u32::try_from(pgid)
        && fg_pid > 0
        && let Some(dir) = read_proc_cwd(fg_pid)
    {
        return Some(dir);
    }
    if shell_pid > 0 {
        return read_proc_cwd(shell_pid);
    }
    None
}

#[cfg(target_os = "linux")]
fn read_proc_cwd(pid: u32) -> Option<String> {
    std::fs::read_link(format!("/proc/{pid}/cwd"))
        .ok()
        .filter(|path| path.is_dir())
        .map(|path| path.to_string_lossy().into_owned())
}

#[cfg(not(target_os = "linux"))]
pub fn process_cwd(_shell_pid: u32, _foreground_pgid: Option<i32>) -> Option<String> {
    None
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
pub fn signal_process_term(pid: u32) -> io::Result<()> {
    let raw_pid = i32::try_from(pid)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "PID out of range"))?;
    if raw_pid <= 1 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "refusing to signal PID <= 1",
        ));
    }
    // SAFETY: `raw_pid` is verified > 1 so `kill` targets a single non-system process.
    if unsafe { libc::kill(raw_pid, libc::SIGTERM) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(not(unix))]
pub fn signal_process_term(_pid: u32) -> std::io::Result<()> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "stopping processes is only supported on Unix",
    ))
}

#[cfg(unix)]
pub fn local_clock_hhmm() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as libc::time_t)
        .unwrap_or(0);
    let mut tm = std::mem::MaybeUninit::<libc::tm>::zeroed();
    // SAFETY: `now` and `tm` are valid stack pointers; `localtime_r` is thread-safe.
    let res = unsafe { libc::localtime_r(&now, tm.as_mut_ptr()) };
    if res.is_null() {
        return "--:--".to_string();
    }
    // SAFETY: `localtime_r` returned non-null, confirming `tm` was initialized.
    let local = unsafe { tm.assume_init() };
    format!("{:02}:{:02}", local.tm_hour, local.tm_min)
}

#[cfg(not(unix))]
pub fn local_clock_hhmm() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let hours = (secs / 3600) % 24;
    let mins = (secs / 60) % 60;
    format!("{hours:02}:{mins:02}")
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
