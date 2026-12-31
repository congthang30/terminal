#[cfg(unix)]
use std::io;
#[cfg(unix)]
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
#[cfg(unix)]
use std::os::unix::net::UnixStream;

#[cfg(target_os = "linux")]
pub fn unix_peer_credentials(stream: &UnixStream) -> io::Result<(u32, u32)> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let expected_len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    let mut len = expected_len;
    // SAFETY: `cred` and `len` are valid stack pointers matching `SO_PEERCRED` on Linux.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut cred).cast::<libc::c_void>(),
            &raw mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    if len != expected_len || cred.pid <= 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid SO_PEERCRED payload",
        ));
    }
    let pid = u32::try_from(cred.pid)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid peer pid"))?;
    Ok((cred.uid, pid))
}

#[cfg(all(unix, not(target_os = "linux")))]
pub fn unix_peer_credentials(_stream: &UnixStream) -> io::Result<(u32, u32)> {
    Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "SO_PEERCRED verification requires Linux",
    ))
}

#[cfg(unix)]
pub fn current_uid() -> u32 {
    // SAFETY: `geteuid` has no preconditions and is thread-safe.
    unsafe { libc::geteuid() }
}

#[cfg(not(unix))]
pub fn current_uid() -> u32 {
    0
}

#[cfg(target_os = "linux")]
pub fn pid_is_descendant_of(pid: u32, ancestor_pid: u32) -> bool {
    let start = read_linux_process_start_time(ancestor_pid);
    pid_is_descendant_with_start_time(pid, ancestor_pid, start)
}

#[cfg(target_os = "linux")]
pub fn pid_is_descendant_with_start_time(
    pid: u32,
    ancestor_pid: u32,
    expected_ancestor_start: Option<u64>,
) -> bool {
    if pid == 0 || ancestor_pid == 0 {
        return false;
    }
    // Fail closed if ancestor start time is unknown (defends against PID reuse).
    let Some(expected) = expected_ancestor_start else {
        return false;
    };
    if read_linux_process_start_time(ancestor_pid) != Some(expected) {
        return false;
    }
    let Some(peer_start) = read_linux_process_start_time(pid) else {
        return false;
    };
    if peer_start < expected {
        return false;
    }
    if pid == ancestor_pid {
        return read_linux_process_start_time(ancestor_pid) == Some(expected);
    }
    let mut current = pid;
    for _ in 0..16 {
        let Some(ppid) = read_linux_ppid(current) else {
            return false;
        };
        if ppid == ancestor_pid {
            // Re-verify ancestor start time after walk to close mid-walk PID-reuse window.
            return read_linux_process_start_time(ancestor_pid) == Some(expected);
        }
        if ppid <= 1 || ppid == current {
            return false;
        }
        current = ppid;
    }
    false
}

#[cfg(not(target_os = "linux"))]
pub fn pid_is_descendant_of(pid: u32, ancestor_pid: u32) -> bool {
    pid != 0 && pid == ancestor_pid
}

#[cfg(not(target_os = "linux"))]
pub fn pid_is_descendant_with_start_time(
    pid: u32,
    ancestor_pid: u32,
    _expected_ancestor_start: Option<u64>,
) -> bool {
    pid != 0 && pid == ancestor_pid
}

#[cfg(target_os = "linux")]
pub fn read_linux_process_start_time(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    let raw = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rparen = raw.rfind(')')?;
    let after = raw.get(rparen + 2..)?;
    // Field 22 in /proc/<pid>/stat is index 19 after ') ' (field 3 is index 0).
    after.split_whitespace().nth(19)?.parse::<u64>().ok()
}

#[cfg(not(target_os = "linux"))]
pub fn read_linux_process_start_time(_pid: u32) -> Option<u64> {
    None
}

#[cfg(target_os = "linux")]
fn read_linux_ppid(pid: u32) -> Option<u32> {
    let raw = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let rparen = raw.rfind(')')?;
    let after = raw.get(rparen + 2..)?;
    let mut fields = after.split_whitespace();
    let _state = fields.next()?;
    fields.next()?.parse::<u32>().ok()
}

#[cfg(unix)]
pub fn create_inheritable_secret_pipe(secret: &[u8]) -> io::Result<(OwnedFd, i32)> {
    use std::io::Write;
    if secret.len() > 4096 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "bootstrap secret exceeds pipe atomic write limit",
        ));
    }

    let mut fds = [0i32; 2];
    #[cfg(target_os = "linux")]
    // SAFETY: `fds` is a valid 2-element array for `libc::pipe2` with atomic O_CLOEXEC.
    let pipe_rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
    #[cfg(not(target_os = "linux"))]
    // SAFETY: `fds` is a valid 2-element array for `libc::pipe`.
    let pipe_rc = unsafe { libc::pipe(fds.as_mut_ptr()) };
    if pipe_rc != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fds[0]` and `fds[1]` are fresh file descriptors created by pipe/pipe2.
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    // SAFETY: `fds[1]` is owned exclusively by `writer`.
    let mut writer = unsafe { std::fs::File::from_raw_fd(fds[1]) };
    #[cfg(not(target_os = "linux"))]
    // SAFETY: `writer` owns a valid FD; set FD_CLOEXEC so child does not inherit write end.
    if unsafe { libc::fcntl(writer.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `read_fd` owns a valid FD; clearing FD_CLOEXEC allows direct child to inherit read end only.
    if unsafe { libc::fcntl(read_fd.as_raw_fd(), libc::F_SETFD, 0) } != 0 {
        return Err(io::Error::last_os_error());
    }
    writer.write_all(secret)?;
    drop(writer);
    let raw_read = read_fd.as_raw_fd();
    Ok((read_fd, raw_read))
}

/// Reads and consumes a process-inherited read-only pipe file descriptor (`raw_fd > 2`).
///
/// # Safety
/// Caller must ensure `raw_fd` is exclusively owned by this process as an inherited bootstrap pipe
/// and is not concurrently owned or closed by any other `File`/`OwnedFd`.
#[cfg(unix)]
pub unsafe fn read_inherited_pipe_fd(raw_fd: i32, max_bytes: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;

    if raw_fd <= 2 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing to read stdio fd as bootstrap pipe",
        ));
    }
    let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: `st` points to valid stack storage; `fstat` does not take ownership of `raw_fd`.
    if unsafe { libc::fstat(raw_fd, st.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fstat` returned 0 so `st` is initialized.
    let stat_val = unsafe { st.assume_init() };
    if (stat_val.st_mode & libc::S_IFMT) != libc::S_IFIFO {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "bootstrap fd is not a pipe",
        ));
    }
    // SAFETY: Caller guarantees exclusive ownership of `raw_fd` (verified > 2 and S_IFIFO).
    let file = unsafe { std::fs::File::from_raw_fd(raw_fd) };
    let cap = u64::try_from(max_bytes.saturating_add(1)).unwrap_or(u64::MAX);
    let mut limited = file.take(cap);
    let mut buf = Vec::new();
    limited.read_to_end(&mut buf)?;
    if buf.len() > max_bytes {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "bootstrap secret exceeded maximum length",
        ));
    }
    Ok(buf)
}

/// Non-Unix stub for inherited pipe bootstrap.
///
/// # Safety
/// Always returns `Unsupported` on non-Unix platforms.
#[cfg(not(unix))]
pub unsafe fn read_inherited_pipe_fd(_raw_fd: i32, _max_bytes: usize) -> std::io::Result<Vec<u8>> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "inherited pipe FD bootstrap is only supported on Unix",
    ))
}
