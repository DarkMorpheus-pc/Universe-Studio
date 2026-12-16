use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::process::Stdio;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{Mutex, oneshot};
use universe_core::{StudioError, StudioResult, find_binary_in_path};
use universe_fs::resolve_workspace_path;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DebuggerEvent {
    Output {
        session_id: String,
        text: String,
    },
    Stopped {
        session_id: String,
        reason: String,
        raw: String,
    },
    Running {
        session_id: String,
    },
    Exited {
        session_id: String,
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DebuggerSessionInfo {
    pub session_id: String,
    pub binary_path: String,
    pub gdb_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MiCommandResult {
    pub class_name: String,
    pub payload: String,
}

struct ActiveDebugSession {
    stdin: Mutex<ChildStdin>,
    child: Mutex<Child>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<MiCommandResult>>>>,
    next_token: AtomicU64,
}

pub type DebugEmitFn = Arc<dyn Fn(DebuggerEvent) + Send + Sync>;

pub struct DebugManager {
    sessions: Mutex<HashMap<String, Arc<ActiveDebugSession>>>,
    emit: DebugEmitFn,
}

impl DebugManager {
    pub fn new(emit: DebugEmitFn) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            emit,
        }
    }

    pub async fn start_session(
        &self,
        workspace_root: &Path,
        relative_binary: &str,
        user_approved: bool,
    ) -> StudioResult<DebuggerSessionInfo> {
        if !user_approved {
            return Err(StudioError::Config(
                "Hata ayıklayıcı (GDB) başlatmak için kullanıcı onayı (userApproved=true) gereklidir."
                    .into(),
            ));
        }

        let gdb_path = find_binary_in_path("gdb").ok_or_else(|| {
            StudioError::Config("Sistemde `gdb` bulunamadı (Fedora: sudo dnf install gdb).".into())
        })?;

        let bin_path = resolve_workspace_path(workspace_root, Path::new(relative_binary))?;
        if !bin_path.is_file() {
            return Err(StudioError::InvalidPath {
                path: bin_path.display().to_string(),
                reason: "Hedef çalıştırılabilir dosya bulunamadı".into(),
            });
        }

        let mut child = Command::new(&gdb_path)
            .args(["--interpreter=mi2", "--quiet"])
            .arg(&bin_path)
            .current_dir(workspace_root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .map_err(|e| StudioError::Config(format!("GDB başlatılamadı: {e}")))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| StudioError::Config("GDB stdin açılamadı".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| StudioError::Config("GDB stdout açılamadı".into()))?;
        let stderr = child.stderr.take();

        let session_id = Uuid::new_v4().to_string();
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<MiCommandResult>>>> =
            Arc::new(Mutex::new(HashMap::new()));

        let session = Arc::new(ActiveDebugSession {
            stdin: Mutex::new(stdin),
            child: Mutex::new(child),
            pending: pending.clone(),
            next_token: AtomicU64::new(1),
        });

        self.sessions
            .lock()
            .await
            .insert(session_id.clone(), session);

        let emit_out = self.emit.clone();
        let sid_out = session_id.clone();
        let pending_out = pending.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed == "(gdb)" {
                    continue;
                }
                if let Some((tok, class_name, payload)) = parse_mi_result_record(trimmed) {
                    if let Some(tx) = pending_out.lock().await.remove(&tok) {
                        let _ = tx.send(MiCommandResult {
                            class_name: class_name.clone(),
                            payload: payload.clone(),
                        });
                    }
                    if class_name == "running" {
                        (emit_out)(DebuggerEvent::Running {
                            session_id: sid_out.clone(),
                        });
                    }
                } else if let Some(rest) = trimmed.strip_prefix("*stopped") {
                    let reason = extract_mi_field(rest, "reason").unwrap_or_else(|| "stopped".into());
                    (emit_out)(DebuggerEvent::Stopped {
                        session_id: sid_out.clone(),
                        reason: reason.clone(),
                        raw: trimmed.to_string(),
                    });
                    if reason.starts_with("exited") {
                        (emit_out)(DebuggerEvent::Exited {
                            session_id: sid_out.clone(),
                            reason,
                        });
                    }
                } else if trimmed.starts_with('~') || trimmed.starts_with('&') || trimmed.starts_with('@') {
                    let text = unquote_mi_stream(&trimmed[1..]);
                    (emit_out)(DebuggerEvent::Output {
                        session_id: sid_out.clone(),
                        text,
                    });
                }
            }
        });

        if let Some(err) = stderr {
            let emit_err = self.emit.clone();
            let sid_err = session_id.clone();
            tokio::spawn(async move {
                let mut lines = BufReader::new(err).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    (emit_err)(DebuggerEvent::Output {
                        session_id: sid_err.clone(),
                        text: line,
                    });
                }
            });
        }

        Ok(DebuggerSessionInfo {
            session_id,
            binary_path: bin_path.display().to_string(),
            gdb_path: gdb_path.display().to_string(),
        })
    }

    pub async fn send_mi(&self, session_id: &str, command: &str) -> StudioResult<MiCommandResult> {
        let session = self
            .sessions
            .lock()
            .await
            .get(session_id)
            .cloned()
            .ok_or_else(|| StudioError::Config(format!("Hata ayıklama oturumu bulunamadı: {session_id}")))?;

        let clean = command.replace(['\r', '\n'], " ");
        let tok = session.next_token.fetch_add(1, Ordering::SeqCst);
        let (tx, rx) = oneshot::channel();
        session.pending.lock().await.insert(tok, tx);

        {
            let mut stdin = session.stdin.lock().await;
            let wire = format!("{tok}{clean}\n");
            stdin
                .write_all(wire.as_bytes())
                .await
                .map_err(|e| StudioError::Config(format!("GDB yazma hatası: {e}")))?;
            stdin
                .flush()
                .await
                .map_err(|e| StudioError::Config(format!("GDB flush hatası: {e}")))?;
        }

        let res = match tokio::time::timeout(Duration::from_secs(10), rx).await {
            Ok(Ok(r)) => r,
            Ok(Err(_)) => {
                session.pending.lock().await.remove(&tok);
                return Err(StudioError::Config("GDB/MI yanıt kanalı kapandı".into()));
            }
            Err(_) => {
                session.pending.lock().await.remove(&tok);
                return Err(StudioError::Config(format!("GDB/MI zaman aşımı: {clean}")));
            }
        };

        if res.class_name == "error" {
            return Err(StudioError::Config(format!("GDB hatası: {}", res.payload)));
        }
        Ok(res)
    }

    pub async fn set_breakpoint(
        &self,
        session_id: &str,
        file: &str,
        line: usize,
    ) -> StudioResult<MiCommandResult> {
        let safe_file = file.replace(['"', '\n', '\r'], "");
        self.send_mi(session_id, &format!("-break-insert \"{safe_file}:{line}\""))
            .await
    }

    pub async fn run(&self, session_id: &str) -> StudioResult<MiCommandResult> {
        self.send_mi(session_id, "-exec-run").await
    }

    pub async fn continue_exec(&self, session_id: &str) -> StudioResult<MiCommandResult> {
        self.send_mi(session_id, "-exec-continue").await
    }

    pub async fn step_over(&self, session_id: &str) -> StudioResult<MiCommandResult> {
        self.send_mi(session_id, "-exec-next").await
    }

    pub async fn step_into(&self, session_id: &str) -> StudioResult<MiCommandResult> {
        self.send_mi(session_id, "-exec-step").await
    }

    pub async fn stack_frames(&self, session_id: &str) -> StudioResult<MiCommandResult> {
        self.send_mi(session_id, "-stack-list-frames").await
    }

    pub async fn evaluate(&self, session_id: &str, expr: &str) -> StudioResult<MiCommandResult> {
        let escaped = expr.replace('"', "\\\"");
        self.send_mi(session_id, &format!("-data-evaluate-expression \"{escaped}\""))
            .await
    }

    pub async fn stop_session(&self, session_id: &str) -> StudioResult<()> {
        if let Some(session) = self.sessions.lock().await.remove(session_id) {
            {
                let mut stdin = session.stdin.lock().await;
                let _ = stdin.write_all(b"999999-gdb-exit\n").await;
                let _ = stdin.flush().await;
            }
            let mut child = session.child.lock().await;
            let _ = tokio::time::timeout(Duration::from_millis(400), child.wait()).await;
            let _ = child.kill().await;
        }
        Ok(())
    }

    pub async fn shutdown_all(&self) {
        let ids: Vec<String> = self.sessions.lock().await.keys().cloned().collect();
        for id in ids {
            let _ = self.stop_session(&id).await;
        }
    }
}

fn parse_mi_result_record(line: &str) -> Option<(u64, String, String)> {
    let caret = line.find('^')?;
    let tok_str = &line[..caret];
    if tok_str.is_empty() || !tok_str.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let tok: u64 = tok_str.parse().ok()?;
    let rest = &line[caret + 1..];
    let (class_name, payload) = match rest.find(',') {
        Some(comma) => (rest[..comma].to_string(), rest[comma + 1..].to_string()),
        None => (rest.to_string(), String::new()),
    };
    Some((tok, class_name, payload))
}

fn extract_mi_field(mi: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=\"");
    let start = mi.find(&needle)? + needle.len();
    let tail = &mi[start..];
    let end = tail.find('"')?;
    Some(tail[..end].to_string())
}

fn unquote_mi_stream(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        trimmed[1..trimmed.len() - 1]
            .replace("\\n", "\n")
            .replace("\\t", "\t")
            .replace("\\\"", "\"")
    } else {
        trimmed.to_string()
    }
}
