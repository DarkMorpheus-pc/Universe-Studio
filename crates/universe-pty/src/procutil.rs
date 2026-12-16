//! Linux process helpers that make session cleanup free of PID-reuse races.
//!
//! * `pidfd`s pin ONE exact process: a signal sent through a pidfd can never hit a recycled PID.
//! * `/proc` is scanned for members of the shell's *session* (sid == shell pid).
#![cfg(unix)]

use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

pub fn pidfd_open(pid: u32) -> Option<OwnedFd> {
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid as libc::pid_t, 0) };
    if fd < 0 {
        None
    } else {
        Some(unsafe { OwnedFd::from_raw_fd(fd as i32) })
    }
}

/// Sends `sig` to the exact process behind `fd`. Returns false (ESRCH) if it is already reaped.
pub fn pidfd_signal(fd: &OwnedFd, sig: i32) -> bool {
    let rc = unsafe {
        libc::syscall(
            libc::SYS_pidfd_send_signal,
            fd.as_raw_fd(),
            sig,
            std::ptr::null::<libc::siginfo_t>(),
            0,
        )
    };
    rc == 0
}

/// Blocks until the process exits WITHOUT reaping it (it stays a zombie, so its PID stays reserved).
/// Returns false if the kernel refused (e.g. ECHILD, or no `P_PIDFD` support): the caller must then
/// NOT assume the process is dead.
pub fn wait_exit_without_reaping(fd: &OwnedFd) -> bool {
    loop {
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        let rc = unsafe {
            libc::waitid(
                libc::P_PIDFD,
                fd.as_raw_fd() as libc::id_t,
                &mut info,
                libc::WEXITED | libc::WNOWAIT,
            )
        };
        if rc == 0 {
            return true;
        }
        if std::io::Error::last_os_error().raw_os_error() != Some(libc::EINTR) {
            return false;
        }
    }
}

/// (state, session id) of a live process, from /proc/<pid>/stat.
fn stat_state_and_sid(pid: u32) -> Option<(char, u32)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // "pid (comm) S ppid pgrp session ..." – comm may contain spaces/parens, so split after the last ')'
    let rest = stat.rsplit(')').next()?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    let state = fields.first()?.chars().next()?;
    let sid = fields.get(3)?.parse::<u32>().ok()?;
    Some((state, sid))
}

pub fn is_alive(pid: u32) -> bool {
    matches!(stat_state_and_sid(pid), Some((state, _)) if state != 'Z' && state != 'X')
}

/// Session id of a live process.
pub fn session_of(pid: u32) -> Option<u32> {
    stat_state_and_sid(pid).map(|(_, sid)| sid)
}

/// PIDs of live (non-zombie) processes whose session id equals `sid`.
pub fn session_members(sid: u32) -> Vec<u32> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()))
        .filter(|pid| matches!(stat_state_and_sid(*pid), Some((s, id)) if s != 'Z' && s != 'X' && id == sid))
        .collect()
}

/// SIGKILLs `pid` only if, AFTER pinning it with a pidfd, it is still in session `sid`.
pub fn kill_if_in_session(pid: u32, sid: u32) -> bool {
    let Some(fd) = pidfd_open(pid) else {
        return false;
    };
    match stat_state_and_sid(pid) {
        Some((state, id)) if id == sid && state != 'Z' && state != 'X' => pidfd_signal(&fd, libc::SIGKILL),
        _ => false,
    }
}
