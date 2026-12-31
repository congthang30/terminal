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
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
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
    if pid == 0 || ancestor_pid == 0 {
        return false;
    }
    if pid == ancestor_pid {
        return true;
    }
    let mut current = pid;
    for _ in 0..16 {
        let Some(ppid) = read_linux_ppid(current) else {
            return false;
        };
        if ppid == ancestor_pid {
            return true;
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

    let mut fds = [0i32; 2];
    // SAFETY: `fds` is a valid 2-element array for `libc::pipe`.
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `fds[0]` and `fds[1]` are fresh file descriptors created by `pipe`.
    let read_fd = unsafe { OwnedFd::from_raw_fd(fds[0]) };
    // SAFETY: `fds[1]` is owned exclusively by `writer`.
    let mut writer = unsafe { std::fs::File::from_raw_fd(fds[1]) };
    // SAFETY: `fds[1]` is valid; setting FD_CLOEXEC prevents child processes from keeping write end.
    let _ = unsafe { libc::fcntl(writer.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
    // SAFETY: `fds[0]` is valid; clearing FD_CLOEXEC allows direct child to inherit read end only.
    let _ = unsafe { libc::fcntl(read_fd.as_raw_fd(), libc::F_SETFD, 0) };
    writer.write_all(secret)?;
    drop(writer);
    let raw_read = read_fd.as_raw_fd();
    Ok((read_fd, raw_read))
}

#[cfg(unix)]
pub fn read_inherited_pipe_fd(raw_fd: i32, max_bytes: usize) -> io::Result<Vec<u8>> {
    use std::io::Read;

    if raw_fd <= 2 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "refusing to read stdio fd as bootstrap pipe",
        ));
    }
    // SAFETY: `raw_fd` is an inherited read-only pipe FD > 2 owned by this process; wrapping in File closes it on drop.
    let file = unsafe { std::fs::File::from_raw_fd(raw_fd) };
    let mut limited = file.take(u64::try_from(max_bytes + 1).unwrap_or(1024));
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

#[cfg(not(unix))]
pub fn read_inherited_pipe_fd(_raw_fd: i32, _max_bytes: usize) -> std::io::Result<Vec<u8>> {
    Err(std::io::Error::new(
        std::io::ErrorKind::Unsupported,
        "inherited pipe FD bootstrap is only supported on Unix",
    ))
}
