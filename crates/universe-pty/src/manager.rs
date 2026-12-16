use crate::ai_policy::SessionOwner;
use crate::shell::resolve_shell;
use base64::Engine as _;
use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{RecvTimeoutError, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use universe_core::{StudioError, StudioResult};

/// Max sessions alive at the same time.
pub const MAX_SESSIONS: usize = 16;
/// Reader -> batcher channel capacity (in chunks). A full channel blocks the reader thread,
/// which in turn lets the kernel PTY buffer fill and throttles the child process (backpressure).
const CHANNEL_CAPACITY: usize = 32;
const READ_CHUNK: usize = 16 * 1024;
/// Output chunks are coalesced for at most this long before being emitted as ONE event.
const BATCH_WINDOW: Duration = Duration::from_millis(6);
const MAX_BATCH_BYTES: usize = 64 * 1024;
const MAX_WRITE_BYTES: usize = 64 * 1024;
/// How long processes get to react to SIGHUP before they are SIGKILLed.
const HANGUP_GRACE: Duration = Duration::from_millis(400);
/// If the shell is gone but something (e.g. a `setsid` daemon) keeps the PTY open, the session is
/// reported as exited after this long anyway so the slot is never leaked.
const ESCAPEE_GRACE: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PtySpawnRequest {
    pub cwd: String,
    pub cols: u16,
    pub rows: u16,
    #[serde(default)]
    pub shell: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PtySessionInfo {
    pub session_id: String,
    pub shell: String,
    pub shell_path: String,
    pub cwd: String,
    pub cols: u16,
    pub rows: u16,
    pub owner: SessionOwner,
    pub pid: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum PtyEvent {
    /// Raw terminal bytes (base64) – already batched, never one event per character.
    #[serde(rename_all = "camelCase")]
    Output { session_id: String, data_base64: String },
    #[serde(rename_all = "camelCase")]
    Exit {
        session_id: String,
        exit_code: Option<u32>,
        closed_by_user: bool,
    },
}

pub type EmitFn = Arc<dyn Fn(PtyEvent) + Send + Sync>;

struct Session {
    info: PtySessionInfo,
    master: Mutex<Box<dyn MasterPty + Send>>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    #[cfg(unix)]
    pidfd: Option<std::os::fd::OwnedFd>,
    /// Becomes true (under this lock) right before the shell is reaped. Every signal to the shell
    /// or its session is sent while holding the lock with `false`, so a PID can never be signalled
    /// after it was released for reuse.
    reaped: Mutex<bool>,
    closed_by_user: AtomicBool,
    exit_emitted: AtomicBool,
}

type SessionMap = Arc<Mutex<HashMap<String, Arc<Session>>>>;

/// Manages independent real PTY sessions (bash/zsh/fish/sh).
pub struct PtyManager {
    sessions: SessionMap,
    emit: EmitFn,
}

fn lock_err(what: &str) -> StudioError {
    StudioError::Pty(format!("{what} kilidi bozuldu"))
}

/// Emits the Exit event exactly once and frees the session slot.
fn finish_session(sessions: &SessionMap, session: &Session, emit: &EmitFn, exit_code: Option<u32>) {
    if session.exit_emitted.swap(true, Ordering::SeqCst) {
        return;
    }
    let sid = session.info.session_id.clone();
    if let Ok(mut guard) = sessions.lock() {
        guard.remove(&sid);
    }
    emit(PtyEvent::Exit {
        session_id: sid,
        exit_code,
        closed_by_user: session.closed_by_user.load(Ordering::SeqCst),
    });
}

impl Session {
    #[cfg(unix)]
    fn shell_pid(&self) -> Option<u32> {
        self.info.pid
    }

    /// Runs `f` only while the shell is guaranteed NOT to be reaped yet (its PID is still ours).
    fn while_shell_unreaped<R>(&self, f: impl FnOnce() -> R) -> Option<R> {
        let guard = self.reaped.lock().ok()?;
        if *guard {
            return None;
        }
        let out = f();
        drop(guard);
        Some(out)
    }

    /// SIGKILLs everything still alive in the shell's session, then the shell itself.
    #[cfg(unix)]
    fn force_kill_session_locked(&self) {
        if let Some(pid) = self.shell_pid() {
            for member in crate::procutil::session_members(pid) {
                crate::procutil::kill_if_in_session(member, pid);
            }
        }
        match &self.pidfd {
            Some(fd) => {
                crate::procutil::pidfd_signal(fd, libc::SIGKILL);
            }
            None => {
                if let Ok(mut k) = self.killer.lock() {
                    let _ = k.kill();
                }
            }
        }
    }
}

impl PtyManager {
    pub fn new(emit: EmitFn) -> Self {
        Self {
            sessions: Arc::new(Mutex::new(HashMap::new())),
            emit,
        }
    }

    /// Spawns a real shell attached to a fresh PTY.
    pub fn spawn(&self, req: &PtySpawnRequest, owner: SessionOwner) -> StudioResult<PtySessionInfo> {
        if req.cols == 0 || req.rows == 0 {
            return Err(StudioError::Pty("Terminal boyutu sıfır olamaz".into()));
        }
        let cwd = PathBuf::from(&req.cwd);
        if !cwd.is_dir() {
            return Err(StudioError::InvalidPath {
                path: req.cwd.clone(),
                reason: "Terminal çalışma dizini mevcut bir klasör olmalı".into(),
            });
        }
        {
            let guard = self.sessions.lock().map_err(|_| lock_err("Oturum tablosu"))?;
            if guard.len() >= MAX_SESSIONS {
                return Err(StudioError::Pty(format!(
                    "En fazla {MAX_SESSIONS} eşzamanlı terminal oturumu açılabilir"
                )));
            }
        }

        let shell = resolve_shell(req.shell.as_deref())?;
        let pty_system = native_pty_system();
        let pair = pty_system
            .openpty(PtySize {
                rows: req.rows,
                cols: req.cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| StudioError::Pty(format!("PTY açılamadı: {e}")))?;

        let mut cmd = CommandBuilder::new(&shell.path);
        cmd.cwd(&cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");

        let child = pair
            .slave
            .spawn_command(cmd)
            .map_err(|e| StudioError::Pty(format!("Shell başlatılamadı ({}): {e}", shell.path)))?;
        drop(pair.slave);

        let pid = child.process_id();
        let killer = child.clone_killer();
        // pin the exact process (the child is unreaped, so its PID is valid right now)
        #[cfg(unix)]
        let pidfd = pid.and_then(crate::procutil::pidfd_open);

        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| StudioError::Pty(format!("PTY okuyucu oluşturulamadı: {e}")));
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| StudioError::Pty(format!("PTY yazıcı oluşturulamadı: {e}")));
        let (mut reader, writer) = match (reader, writer) {
            (Ok(r), Ok(w)) => (r, w),
            (Err(e), _) | (_, Err(e)) => {
                let mut child = child;
                let _ = child.kill();
                let _ = child.wait();
                return Err(e);
            }
        };

        let session_id = format!("pty-{}", uuid::Uuid::new_v4());
        let info = PtySessionInfo {
            session_id: session_id.clone(),
            shell: shell.name,
            shell_path: shell.path,
            cwd: req.cwd.clone(),
            cols: req.cols,
            rows: req.rows,
            owner,
            pid,
        };
        let session = Arc::new(Session {
            info: info.clone(),
            master: Mutex::new(pair.master),
            writer: Mutex::new(writer),
            killer: Mutex::new(killer),
            #[cfg(unix)]
            pidfd,
            reaped: Mutex::new(false),
            closed_by_user: AtomicBool::new(false),
            exit_emitted: AtomicBool::new(false),
        });
        self.sessions
            .lock()
            .map_err(|_| lock_err("Oturum tablosu"))?
            .insert(session_id.clone(), Arc::clone(&session));

        let (code_tx, code_rx) = channel::<Option<u32>>();
        let (tx, rx) = sync_channel::<Vec<u8>>(CHANNEL_CAPACITY);

        // Waiter thread: owns the child. Detects exit WITHOUT reaping, cleans the session, reaps.
        let waiter = {
            let session = Arc::clone(&session);
            let sessions = Arc::clone(&self.sessions);
            let emit = Arc::clone(&self.emit);
            let mut child = child;
            std::thread::Builder::new()
                .name(format!("{session_id}-waiter"))
                .spawn(move || {
                    // `pinned` is only true if waitid(WNOWAIT) actually observed the exit. If the kernel
                    // refused (ECHILD / no P_PIDFD) we must not pretend the shell is dead.
                    #[cfg(unix)]
                    let pinned = match &session.pidfd {
                        Some(fd) => crate::procutil::wait_exit_without_reaping(fd),
                        None => false,
                    };
                    #[cfg(not(unix))]
                    let pinned = false;

                    let code = if pinned {
                        #[cfg(unix)]
                        {
                            // The shell is now a zombie: its PID (and session id) are still reserved.
                            if session.closed_by_user.load(Ordering::SeqCst)
                                && let Some(pid) = session.shell_pid()
                            {
                                let deadline = Instant::now() + HANGUP_GRACE;
                                while Instant::now() < deadline
                                    && !crate::procutil::session_members(pid).is_empty()
                                {
                                    std::thread::sleep(Duration::from_millis(20));
                                }
                            }
                        }
                        let mut reaped = match session.reaped.lock() {
                            Ok(g) => g,
                            Err(p) => p.into_inner(),
                        };
                        #[cfg(unix)]
                        if session.closed_by_user.load(Ordering::SeqCst)
                            && let Some(pid) = session.shell_pid()
                        {
                            // user closed the terminal: nothing started from it may survive
                            for member in crate::procutil::session_members(pid) {
                                crate::procutil::kill_if_in_session(member, pid);
                            }
                        }
                        *reaped = true; // set BEFORE the PID is released by wait()
                        child.wait().ok().map(|s| s.exit_code())
                    } else {
                        // KNOWN LIMITATION (documented, not hidden): without a working pidfd (kernel < 5.4,
                        // or waitid refused) the PID-reuse guarantees above do not hold. We then only do a
                        // plain blocking wait; `reaped` is set after the fact and portable-pty's
                        // `killer.kill()` is used as the (not guaranteed SIGKILL) fallback.
                        let code = child.wait().ok().map(|s| s.exit_code());
                        if let Ok(mut reaped) = session.reaped.lock() {
                            *reaped = true;
                        }
                        code
                    };
                    let _ = code_tx.send(code);
                    // A process that escaped (setsid) can keep the PTY open forever; never leak the slot.
                    std::thread::sleep(ESCAPEE_GRACE);
                    finish_session(&sessions, &session, &emit, code);
                })
        };
        if let Err(e) = waiter {
            return Err(self.abort_spawn(&session, format!("Bekleyici thread başlatılamadı: {e}")));
        }

        // Reader thread: blocking read -> BOUNDED channel (blocks when the consumer is slow).
        let reader_thread = std::thread::Builder::new()
            .name(format!("{session_id}-reader"))
            .spawn(move || {
                let mut buf = vec![0u8; READ_CHUNK];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if tx.send(buf[..n].to_vec()).is_err() {
                                break;
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                        Err(_) => break, // EIO on Linux == slave closed
                    }
                }
            });
        if let Err(e) = reader_thread {
            return Err(self.abort_spawn(&session, format!("Okuyucu thread başlatılamadı: {e}")));
        }

        // Batcher thread: coalesce chunks into few events, then report exit.
        let batcher = {
            let emit = Arc::clone(&self.emit);
            let sessions = Arc::clone(&self.sessions);
            let session = Arc::clone(&session);
            let sid = session_id.clone();
            std::thread::Builder::new()
                .name(format!("{session_id}-batcher"))
                .spawn(move || {
                    let mut disconnected = false;
                    while !disconnected {
                        let mut batch = match rx.recv() {
                            Ok(first) => first,
                            Err(_) => break,
                        };
                        let deadline = Instant::now() + BATCH_WINDOW;
                        while batch.len() < MAX_BATCH_BYTES {
                            let now = Instant::now();
                            if now >= deadline {
                                break;
                            }
                            match rx.recv_timeout(deadline - now) {
                                Ok(more) => batch.extend_from_slice(&more),
                                Err(RecvTimeoutError::Timeout) => break,
                                Err(RecvTimeoutError::Disconnected) => {
                                    disconnected = true;
                                    break;
                                }
                            }
                        }
                        emit(PtyEvent::Output {
                            session_id: sid.clone(),
                            data_base64: base64::engine::general_purpose::STANDARD.encode(&batch),
                        });
                    }
                    // EOF: every PTY holder is gone. The waiter has (or will) report the exit code.
                    let code = code_rx.recv().ok().flatten();
                    finish_session(&sessions, &session, &emit, code);
                })
        };
        if let Err(e) = batcher {
            return Err(self.abort_spawn(&session, format!("Batcher thread başlatılamadı: {e}")));
        }

        Ok(info)
    }

    /// Spawn failed half-way: free the slot and kill whatever was started.
    fn abort_spawn(&self, session: &Arc<Session>, message: String) -> StudioError {
        if let Ok(mut guard) = self.sessions.lock() {
            guard.remove(&session.info.session_id);
        }
        session.exit_emitted.store(true, Ordering::SeqCst); // no Exit event for a session that never existed
        Self::terminate(session, true);
        StudioError::Pty(message)
    }

    fn get(&self, session_id: &str) -> StudioResult<Arc<Session>> {
        self.sessions
            .lock()
            .map_err(|_| lock_err("Oturum tablosu"))?
            .get(session_id)
            .cloned()
            .ok_or_else(|| StudioError::NotFound(format!("Terminal oturumu bulunamadı: {session_id}")))
    }

    fn get_user_session(&self, session_id: &str) -> StudioResult<Arc<Session>> {
        let session = self.get(session_id)?;
        if session.info.owner != SessionOwner::User {
            return Err(StudioError::Pty(
                "Bu oturum AI'a aittir; kullanıcı terminali IPC'si AI oturumlarına dokunamaz".into(),
            ));
        }
        Ok(session)
    }

    /// Sends user keystrokes / pasted text to a USER session.
    pub fn write_user(&self, session_id: &str, data: &[u8]) -> StudioResult<()> {
        if data.len() > MAX_WRITE_BYTES {
            return Err(StudioError::Pty(format!(
                "Tek seferde en fazla {MAX_WRITE_BYTES} bayt yazılabilir"
            )));
        }
        let session = self.get_user_session(session_id)?;
        let mut writer = session.writer.lock().map_err(|_| lock_err("Yazıcı"))?;
        writer
            .write_all(data)
            .and_then(|_| writer.flush())
            .map_err(|e| StudioError::Pty(format!("Terminale yazılamadı: {e}")))
    }

    pub fn resize_user(&self, session_id: &str, cols: u16, rows: u16) -> StudioResult<()> {
        if cols == 0 || rows == 0 {
            return Err(StudioError::Pty("Terminal boyutu sıfır olamaz".into()));
        }
        let session = self.get_user_session(session_id)?;
        let master = session.master.lock().map_err(|_| lock_err("Master"))?;
        master
            .resize(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| StudioError::Pty(format!("PTY yeniden boyutlandırılamadı: {e}")))
    }

    /// Closes a USER session: hangs up the shell, then force-kills everything left in its session.
    pub fn close_user(&self, session_id: &str) -> StudioResult<()> {
        let session = self.get_user_session(session_id)?;
        Self::terminate(&session, false);
        Ok(())
    }

    /// Two-phase termination, race-free with respect to PID reuse:
    /// 1. SIGHUP the shell through its pidfd (interactive shells forward it to every job, including
    ///    jobs in their own process group). The waiter thread then gives the session
    ///    [`HANGUP_GRACE`] and SIGKILLs leftovers *before* it reaps the shell.
    /// 2. If the shell itself ignores SIGHUP, a sweeper SIGKILLs the session after [`HANGUP_GRACE`].
    ///
    /// All signals are sent while holding `Session::reaped` with `false`, i.e. while the shell is
    /// still unreaped, so its PID / session id cannot belong to anyone else.
    fn terminate(session: &Arc<Session>, wait_for_completion: bool) {
        session.closed_by_user.store(true, Ordering::SeqCst);
        #[cfg(unix)]
        {
            session.while_shell_unreaped(|| match &session.pidfd {
                Some(fd) => {
                    crate::procutil::pidfd_signal(fd, libc::SIGHUP);
                }
                None => {
                    if let Ok(mut k) = session.killer.lock() {
                        let _ = k.kill();
                    }
                }
            });
            let sweep = {
                let session = Arc::clone(session);
                move || {
                    let deadline = Instant::now() + HANGUP_GRACE;
                    while Instant::now() < deadline {
                        if session.reaped.lock().map(|g| *g).unwrap_or(true) {
                            return; // the waiter already cleaned up and reaped
                        }
                        std::thread::sleep(Duration::from_millis(20));
                    }
                    session.while_shell_unreaped(|| session.force_kill_session_locked());
                }
            };
            if wait_for_completion {
                sweep();
            } else {
                let _ = std::thread::Builder::new()
                    .name(format!("{}-sweeper", session.info.session_id))
                    .spawn(sweep);
            }
        }
        #[cfg(not(unix))]
        {
            let _ = wait_for_completion;
            if let Ok(mut k) = session.killer.lock() {
                let _ = k.kill();
            }
        }
    }

    pub fn list(&self) -> StudioResult<Vec<PtySessionInfo>> {
        let guard = self.sessions.lock().map_err(|_| lock_err("Oturum tablosu"))?;
        let mut out: Vec<PtySessionInfo> = guard.values().map(|s| s.info.clone()).collect();
        out.sort_by(|a, b| a.session_id.cmp(&b.session_id));
        Ok(out)
    }

    /// Terminates every session synchronously (called on application exit).
    pub fn close_all(&self) {
        let all: Vec<Arc<Session>> = self
            .sessions
            .lock()
            .map(|g| g.values().cloned().collect())
            .unwrap_or_default();
        for session in &all {
            Self::terminate(session, true);
        }
    }
}

impl Drop for PtyManager {
    fn drop(&mut self) {
        self.close_all();
    }
}
