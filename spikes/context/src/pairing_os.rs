use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::io::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeerCred {
    pub pid: u32,
    pub uid: u32,
    pub gid: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcIdentity {
    pub pid: u32,
    pub ppid: u32,
    pub start_ticks: u64,
}

pub fn peer_credentials(stream: &UnixStream) -> io::Result<PeerCred> {
    let mut cred = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: stream holds a valid Unix socket FD; cred and len match SO_PEERCRED layout on Linux.
    let rc = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&mut cred as *mut libc::ucred).cast::<libc::c_void>(),
            &mut len,
        )
    };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(PeerCred {
        pid: cred.pid.max(0) as u32,
        uid: cred.uid,
        gid: cred.gid,
    })
}

pub fn read_proc_identity(pid: u32) -> io::Result<ProcIdentity> {
    let raw = fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let rparen = raw
        .rfind(')')
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "missing comm end"))?;
    let after = raw[rparen + 1..].trim();
    let fields: Vec<&str> = after.split_whitespace().collect();
    if fields.len() < 20 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "short stat"));
    }
    let ppid = fields[1]
        .parse::<u32>()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad ppid"))?;
    let start_ticks = fields[19]
        .parse::<u64>()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "bad starttime"))?;
    Ok(ProcIdentity {
        pid,
        ppid,
        start_ticks,
    })
}

pub fn is_descendant_of(pid: u32, expected_ancestor_pid: u32, max_hops: usize) -> bool {
    let mut current = pid;
    for _ in 0..=max_hops {
        if current == expected_ancestor_pid {
            return true;
        }
        let Ok(info) = read_proc_identity(current) else {
            return false;
        };
        if info.ppid == 0 || info.ppid == current {
            return false;
        }
        current = info.ppid;
    }
    false
}

pub fn current_uid() -> u32 {
    // SAFETY: geteuid is always safe to call and returns the effective UID.
    unsafe { libc::geteuid() }
}

pub fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700))
}

pub fn create_bootstrap_pipe(inheritable_read_end: bool) -> io::Result<(File, File)> {
    let mut fds = [0 as RawFd; 2];
    // SAFETY: fds is a valid 2-element array for pipe2.
    let rc = unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    if inheritable_read_end {
        // SAFETY: fds[0] is a freshly created valid pipe FD; clearing FD_CLOEXEC enables inheritance.
        let frc = unsafe { libc::fcntl(fds[0], libc::F_SETFD, 0) };
        if frc != 0 {
            let err = io::Error::last_os_error();
            // SAFETY: close freshly created pipe FDs on error path.
            unsafe {
                libc::close(fds[0]);
                libc::close(fds[1]);
            }
            return Err(err);
        }
    }
    // SAFETY: fds[0] and fds[1] are owned valid pipe FDs.
    let reader = unsafe { File::from_raw_fd(fds[0]) };
    // SAFETY: fds[1] is an owned valid pipe FD.
    let writer = unsafe { File::from_raw_fd(fds[1]) };
    Ok((reader, writer))
}

pub fn write_exclusive_bootstrap_file(path: &Path, payload: &[u8]) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.write_all(payload)?;
    file.sync_all()
}

pub fn read_and_unlink_bootstrap_file(path: &Path) -> io::Result<Vec<u8>> {
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() || (meta.permissions().mode() & 0o077) != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "unsafe bootstrap file mode or type",
        ));
    }
    let mut buf = Vec::new();
    file.read_to_end(&mut buf)?;
    fs::remove_file(path)?;
    Ok(buf)
}
