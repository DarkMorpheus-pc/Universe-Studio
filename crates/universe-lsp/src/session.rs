use crate::document::{DocumentStore, OpenAction, normalize_file_uri, path_to_file_uri};
use crate::protocol::{
    IncomingRpc, PublishDiagnosticsParams, RequestId, RpcNotification, RpcRequest, RpcResponse,
    severity_label,
};
use crate::security::{ValidatedLaunch, validate_workspace_doc_path};
use crate::transport::{MAX_MESSAGE_BYTES, read_frame, write_frame};
use crate::LspDiagnostic;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{Mutex, Notify, mpsc, oneshot};
use tracing::{debug, warn};
use universe_core::{StudioError, StudioResult};

pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const NOTIFICATION_BACKPRESSURE_TIMEOUT: Duration = Duration::from_secs(2);
const OUTGOING_QUEUE_CAP: usize = 64;
const MAX_STDERR_LINE_LEN: usize = 2048;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LspSessionState {
    Starting,
    Ready,
    Stopping,
    Stopped,
    Crashed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LspSessionInfo {
    pub session_id: String,
    pub workspace_root: String,
    pub language_id: String,
    pub binary: String,
    pub pid: Option<u32>,
    pub state: LspSessionState,
    pub open_documents: usize,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum LspEvent {
    Diagnostics {
        session_id: String,
        workspace_root: String,
        relative_path: String,
        uri: String,
        version: Option<i32>,
        diagnostics: Vec<LspDiagnostic>,
    },
    Status {
        session: LspSessionInfo,
    },
    Log {
        session_id: String,
        stream: String,
        message: String,
    },
}

pub type LspEventSink = Arc<dyn Fn(LspEvent) + Send + Sync>;

type PendingMap = Arc<Mutex<HashMap<RequestId, oneshot::Sender<StudioResult<Value>>>>>;

struct SessionStateInner {
    state: LspSessionState,
    last_error: Option<String>,
}

pub struct LspSession {
    pub id: String,
    pub workspace_root: PathBuf,
    pub language_id: String,
    pub binary: String,
    pub pid: Option<u32>,
    docs: Arc<Mutex<DocumentStore>>,
    /// Serializes document mutations + outgoing notification enqueueing without holding `docs` across `.await`.
    doc_tx_order: Mutex<()>,
    pending: PendingMap,
    out_tx: mpsc::Sender<Value>,
    next_id: AtomicI64,
    status: Arc<Mutex<SessionStateInner>>,
    kill_tx: Mutex<Option<oneshot::Sender<()>>>,
    exited: Arc<Notify>,
    has_exited: Arc<AtomicBool>,
    supports_pull_diagnostics: AtomicBool,
    emitter: LspEventSink,
}

impl LspSession {
    pub async fn spawn_and_initialize(
        id: String,
        launch: ValidatedLaunch,
        language_id: String,
        initialization_options: Option<Value>,
        emitter: LspEventSink,
        init_timeout: Duration,
    ) -> StudioResult<Arc<Self>> {
        let mut cmd = Command::new(&launch.executable);
        cmd.args(&launch.args)
            .current_dir(&launch.workspace_root)
            .env_clear()
            .envs(&launch.env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);

        let mut child = cmd.spawn().map_err(|e| {
            StudioError::Lsp(format!(
                "Failed to spawn LSP server '{}': {e}",
                launch.executable.display()
            ))
        })?;

        let pid = child.id();
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| StudioError::Lsp("Failed to capture LSP stdin".into()))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| StudioError::Lsp("Failed to capture LSP stdout".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| StudioError::Lsp("Failed to capture LSP stderr".into()))?;

        let (out_tx, mut out_rx) = mpsc::channel::<Value>(OUTGOING_QUEUE_CAP);
        let (kill_tx, kill_rx) = oneshot::channel::<()>();

        let session = Arc::new(Self {
            id: id.clone(),
            workspace_root: launch.workspace_root.clone(),
            language_id: language_id.clone(),
            binary: launch.executable.display().to_string(),
            pid,
            docs: Arc::new(Mutex::new(DocumentStore::default())),
            doc_tx_order: Mutex::new(()),
            pending: Arc::new(Mutex::new(HashMap::new())),
            out_tx: out_tx.clone(),
            next_id: AtomicI64::new(1),
            status: Arc::new(Mutex::new(SessionStateInner {
                state: LspSessionState::Starting,
                last_error: None,
            })),
            kill_tx: Mutex::new(Some(kill_tx)),
            exited: Arc::new(Notify::new()),
            has_exited: Arc::new(AtomicBool::new(false)),
            supports_pull_diagnostics: AtomicBool::new(false),
            emitter: Arc::clone(&emitter),
        });

        session.emit_status().await;

        // 1. Writer task (serialized frames on stdin)
        tokio::spawn(async move {
            let mut w = stdin;
            while let Some(msg) = out_rx.recv().await {
                if let Err(err) = write_frame(&mut w, &msg).await {
                    debug!(error = %err, "LSP writer task stopping");
                    break;
                }
            }
        });

        // 2. Stderr log task (kept strictly separate from stdout JSON-RPC)
        {
            let sid = id.clone();
            let emit = Arc::clone(&emitter);
            tokio::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    let clipped: String = line.chars().take(MAX_STDERR_LINE_LEN).collect();
                    debug!(session_id = %sid, stderr = %clipped, "LSP stderr");
                    emit(LspEvent::Log {
                        session_id: sid.clone(),
                        stream: "stderr".to_string(),
                        message: clipped,
                    });
                }
            });
        }

        // 3. Reader task (stdout JSON-RPC framing)
        {
            let sess = Arc::clone(&session);
            tokio::spawn(async move {
                let mut r = BufReader::new(stdout);
                loop {
                    match read_frame(&mut r, MAX_MESSAGE_BYTES).await {
                        Ok(Some(val)) => {
                            sess.handle_incoming(val).await;
                        }
                        Ok(None) => {
                            debug!(session_id = %sess.id, "LSP stdout EOF");
                            break;
                        }
                        Err(err) => {
                            warn!(session_id = %sess.id, error = %err, "Malformed/oversized LSP frame");
                            sess.fail_pending(format!("LSP protocol error: {err}")).await;
                            let mut st = sess.status.lock().await;
                            if st.state != LspSessionState::Stopping && st.state != LspSessionState::Stopped {
                                st.last_error = Some(err.to_string());
                            }
                            break;
                        }
                    }
                }
            });
        }

        // 4. Child process waiter task (graceful exit + controlled kill)
        {
            let sess = Arc::clone(&session);
            tokio::spawn(async move {
                let exit_res = tokio::select! {
                    st = child.wait() => st,
                    _ = kill_rx => {
                        let _ = child.kill().await;
                        child.wait().await
                    }
                };
                sess.has_exited.store(true, Ordering::SeqCst);
                let crashed_msg = match exit_res {
                    Ok(status) if status.success() => None,
                    Ok(status) => Some(format!("LSP process exited with status {status}")),
                    Err(e) => Some(format!("LSP process wait error: {e}")),
                };
                {
                    let mut st = sess.status.lock().await;
                    if st.state == LspSessionState::Stopping || st.state == LspSessionState::Stopped {
                        st.state = LspSessionState::Stopped;
                    } else {
                        st.state = LspSessionState::Crashed;
                        if st.last_error.is_none() {
                            st.last_error = crashed_msg.clone();
                        }
                    }
                }
                sess.fail_pending(
                    crashed_msg.unwrap_or_else(|| "LSP process terminated".to_string()),
                )
                .await;
                sess.emit_status().await;
                sess.exited.notify_waiters();
            });
        }

        // 5. Perform LSP `initialize` -> `initialized` handshake
        let root_uri = path_to_file_uri(&launch.workspace_root)?;
        let mut init_params = json!({
            "processId": std::process::id(),
            "rootUri": root_uri,
            "workspaceFolders": [{
                "uri": root_uri,
                "name": launch.workspace_root.file_name().and_then(|s| s.to_str()).unwrap_or("workspace"),
            }],
            "capabilities": {
                "textDocument": {
                    "synchronization": {
                        "dynamicRegistration": false,
                        "willSave": false,
                        "willSaveWaitUntil": false,
                        "didSave": true
                    },
                    "publishDiagnostics": {
                        "versionSupport": true
                    },
                    "hover": {
                        "contentFormat": ["markdown", "plaintext"]
                    },
                    "completion": {
                        "completionItem": {
                            "snippetSupport": false,
                            "documentationFormat": ["markdown", "plaintext"]
                        }
                    },
                    "definition": { "linkSupport": true },
                    "references": {},
                    "rename": { "prepareSupport": true },
                    "codeAction": {
                        "codeActionLiteralSupport": {
                            "codeActionKind": {
                                "valueSet": ["quickfix", "refactor", "refactor.extract", "refactor.rewrite", "source"]
                            }
                        }
                    }
                }
            }
        });
        if let Some(opts) = initialization_options {
            init_params["initializationOptions"] = opts;
        }

        match session
            .send_request("initialize", Some(init_params), init_timeout)
            .await
        {
            Ok(init_res) => {
                let pull = init_res
                    .get("capabilities")
                    .and_then(|c| c.get("diagnosticProvider"))
                    .is_some_and(|d| !d.is_null() && d.as_bool() != Some(false));
                session
                    .supports_pull_diagnostics
                    .store(pull, Ordering::SeqCst);
                if let Err(err) = session.send_notification("initialized", Some(json!({}))).await {
                    session.force_kill().await;
                    return Err(err);
                }
                {
                    let mut st = session.status.lock().await;
                    if st.state == LspSessionState::Starting {
                        st.state = LspSessionState::Ready;
                    }
                }
                session.emit_status().await;
                Ok(session)
            }
            Err(err) => {
                session.force_kill().await;
                Err(err)
            }
        }
    }

    async fn handle_incoming(&self, raw: Value) {
        let parsed = match IncomingRpc::from_value(raw) {
            Ok(msg) => msg,
            Err(err) => {
                warn!(session_id = %self.id, error = %err, "Ignoring invalid JSON-RPC message");
                return;
            }
        };

        match parsed {
            IncomingRpc::Response(resp) => {
                let tx = self.pending.lock().await.remove(&resp.id);
                if let Some(tx) = tx {
                    if let Some(err) = resp.error {
                        let _ = tx.send(Err(StudioError::Lsp(format!(
                            "LSP error {}: {}",
                            err.code, err.message
                        ))));
                    } else {
                        let _ = tx.send(Ok(resp.result.unwrap_or(Value::Null)));
                    }
                }
            }
            IncomingRpc::Notification(notif) => {
                self.handle_notification(notif).await;
            }
            IncomingRpc::Request(req) => {
                // Reply politely to server-initiated requests so servers don't stall waiting.
                let reply = match req.method.as_str() {
                    "workspace/configuration" => json!([]),
                    _ => Value::Null,
                };
                let resp = RpcResponse {
                    jsonrpc: "2.0".to_string(),
                    id: req.id,
                    result: Some(reply),
                    error: None,
                };
                if let Ok(val) = serde_json::to_value(resp) {
                    let _ = self.out_tx.try_send(val);
                }
            }
        }
    }

    async fn handle_notification(&self, notif: RpcNotification) {
        if notif.method == "textDocument/publishDiagnostics" {
            let Some(params) = notif.params else { return };
            let Ok(parsed) = serde_json::from_value::<PublishDiagnosticsParams>(params) else {
                warn!(session_id = %self.id, "Invalid publishDiagnostics payload");
                return;
            };
            let norm_uri = normalize_file_uri(&parsed.uri);
            let doc_guard = self.docs.lock().await;
            let Some(doc) = doc_guard.accept_diagnostics(&norm_uri, parsed.version) else {
                debug!(
                    session_id = %self.id,
                    uri = %norm_uri,
                    version = ?parsed.version,
                    "Dropped stale or closed-document diagnostics"
                );
                return;
            };
            let rel_path = doc.relative_path.clone();
            drop(doc_guard);

            let diagnostics: Vec<LspDiagnostic> = parsed
                .diagnostics
                .into_iter()
                .map(|d| LspDiagnostic {
                    file_path: rel_path.clone(),
                    line: d.range.start.line + 1,
                    character: d.range.start.character + 1,
                    severity: severity_label(d.severity).to_string(),
                    message: d.message,
                })
                .collect();

            (self.emitter)(LspEvent::Diagnostics {
                session_id: self.id.clone(),
                workspace_root: self.workspace_root.display().to_string(),
                relative_path: rel_path,
                uri: norm_uri,
                version: parsed.version,
                diagnostics,
            });
        } else if notif.method == "window/logMessage" || notif.method == "window/showMessage" {
            if let Some(msg) = notif
                .params
                .as_ref()
                .and_then(|p| p.get("message"))
                .and_then(Value::as_str)
            {
                (self.emitter)(LspEvent::Log {
                    session_id: self.id.clone(),
                    stream: notif.method,
                    message: msg.chars().take(MAX_STDERR_LINE_LEN).collect(),
                });
            }
        }
    }

    async fn fail_pending(&self, reason: String) {
        let mut map = self.pending.lock().await;
        for (_, tx) in map.drain() {
            let _ = tx.send(Err(StudioError::Lsp(reason.clone())));
        }
    }

    pub async fn info(&self) -> LspSessionInfo {
        let st = self.status.lock().await;
        let open_documents = self.docs.lock().await.list_uris().len();
        LspSessionInfo {
            session_id: self.id.clone(),
            workspace_root: self.workspace_root.display().to_string(),
            language_id: self.language_id.clone(),
            binary: self.binary.clone(),
            pid: self.pid,
            state: st.state,
            open_documents,
            last_error: st.last_error.clone(),
        }
    }

    async fn emit_status(&self) {
        let info = self.info().await;
        (self.emitter)(LspEvent::Status { session: info });
    }

    pub async fn send_request(
        &self,
        method: &str,
        params: Option<Value>,
        timeout: Duration,
    ) -> StudioResult<Value> {
        if self.has_exited.load(Ordering::SeqCst) {
            return Err(StudioError::Lsp("LSP session has already exited".into()));
        }
        let id = RequestId::Number(self.next_id.fetch_add(1, Ordering::SeqCst));
        let req = RpcRequest {
            jsonrpc: "2.0".to_string(),
            id: id.clone(),
            method: method.to_string(),
            params,
        };
        let payload = serde_json::to_value(&req)
            .map_err(|e| StudioError::Lsp(format!("Failed to serialize LSP request: {e}")))?;

        let (tx, rx) = oneshot::channel();
        self.pending.lock().await.insert(id.clone(), tx);

        if let Err(err) = self.out_tx.send(payload).await {
            self.pending.lock().await.remove(&id);
            return Err(StudioError::Lsp(format!("LSP input channel closed: {err}")));
        }

        match tokio::time::timeout(timeout, rx).await {
            Ok(Ok(res)) => res,
            Ok(Err(_)) => Err(StudioError::Lsp("LSP session terminated before replying".into())),
            Err(_) => {
                self.pending.lock().await.remove(&id);
                Err(StudioError::Lsp(format!(
                    "LSP request '{method}' timed out after {} ms",
                    timeout.as_millis()
                )))
            }
        }
    }

    pub async fn send_notification(&self, method: &str, params: Option<Value>) -> StudioResult<()> {
        self.send_notification_with_timeout(method, params, NOTIFICATION_BACKPRESSURE_TIMEOUT)
            .await
    }

    pub async fn send_notification_with_timeout(
        &self,
        method: &str,
        params: Option<Value>,
        backpressure_timeout: Duration,
    ) -> StudioResult<()> {
        if self.has_exited.load(Ordering::SeqCst) {
            return Err(StudioError::Lsp("LSP session has already exited".into()));
        }
        let notif = RpcNotification {
            jsonrpc: "2.0".to_string(),
            method: method.to_string(),
            params,
        };
        let payload = serde_json::to_value(&notif)
            .map_err(|e| StudioError::Lsp(format!("Failed to serialize LSP notification: {e}")))?;
        match tokio::time::timeout(backpressure_timeout, self.out_tx.send(payload)).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(err)) => Err(StudioError::Lsp(format!("LSP input channel closed: {err}"))),
            Err(_) => Err(StudioError::Lsp(format!(
                "LSP notification '{method}' backpressure timeout: server input queue is full"
            ))),
        }
    }

    pub async fn did_open(
        &self,
        relative_path: &str,
        language_id: &str,
        content: &str,
    ) -> StudioResult<i32> {
        let abs = validate_workspace_doc_path(&self.workspace_root, relative_path)?;
        let uri = path_to_file_uri(&abs)?;
        let _order = self.doc_tx_order.lock().await;
        let (method, params, ver) = {
            let mut docs = self.docs.lock().await;
            match docs.open(
                uri.clone(),
                relative_path.to_string(),
                language_id.to_string(),
                content.to_string(),
            ) {
                OpenAction::Opened(ver) => (
                    "textDocument/didOpen",
                    json!({
                        "textDocument": {
                            "uri": uri,
                            "languageId": language_id,
                            "version": ver,
                            "text": content,
                        }
                    }),
                    ver,
                ),
                OpenAction::AlreadyOpenChanged(ver) => (
                    "textDocument/didChange",
                    json!({
                        "textDocument": { "uri": uri, "version": ver },
                        "contentChanges": [{ "text": content }]
                    }),
                    ver,
                ),
            }
        };
        self.send_notification(method, Some(params)).await?;
        self.trigger_pull_diagnostics_if_supported(relative_path, uri, ver)
            .await;
        Ok(ver)
    }

    pub async fn did_change(
        &self,
        relative_path: &str,
        content: &str,
        expected_version: Option<i32>,
    ) -> StudioResult<i32> {
        let abs = validate_workspace_doc_path(&self.workspace_root, relative_path)?;
        let uri = path_to_file_uri(&abs)?;
        let _order = self.doc_tx_order.lock().await;
        let (ver, params) = {
            let mut docs = self.docs.lock().await;
            let ver = docs.change(&uri, content.to_string(), expected_version)?;
            (
                ver,
                json!({
                    "textDocument": { "uri": uri, "version": ver },
                    "contentChanges": [{ "text": content }]
                }),
            )
        };
        self.send_notification("textDocument/didChange", Some(params))
            .await?;
        self.trigger_pull_diagnostics_if_supported(relative_path, uri, ver)
            .await;
        Ok(ver)
    }

    async fn trigger_pull_diagnostics_if_supported(
        &self,
        relative_path: &str,
        uri: String,
        ver: i32,
    ) {
        if !self.supports_pull_diagnostics.load(Ordering::SeqCst) {
            return;
        }
        let Ok(raw) = self
            .send_request(
                "textDocument/diagnostic",
                Some(json!({ "textDocument": { "uri": uri } })),
                Duration::from_secs(5),
            )
            .await
        else {
            return;
        };
        let Some(items) = raw.get("items").and_then(Value::as_array) else {
            return;
        };
        let norm_uri = normalize_file_uri(&uri);
        {
            let docs = self.docs.lock().await;
            if docs.accept_diagnostics(&norm_uri, Some(ver)).is_none() {
                return;
            }
        }
        let parsed: Vec<crate::protocol::WireDiagnostic> = items
            .iter()
            .filter_map(|v| serde_json::from_value(v.clone()).ok())
            .collect();
        let diagnostics: Vec<LspDiagnostic> = parsed
            .into_iter()
            .map(|d| LspDiagnostic {
                file_path: relative_path.to_string(),
                line: d.range.start.line + 1,
                character: d.range.start.character + 1,
                severity: severity_label(d.severity).to_string(),
                message: d.message,
            })
            .collect();
        (self.emitter)(LspEvent::Diagnostics {
            session_id: self.id.clone(),
            workspace_root: self.workspace_root.display().to_string(),
            relative_path: relative_path.to_string(),
            uri: norm_uri,
            version: Some(ver),
            diagnostics,
        });
    }

    pub async fn did_save(&self, relative_path: &str, content: Option<&str>) -> StudioResult<()> {
        let abs = validate_workspace_doc_path(&self.workspace_root, relative_path)?;
        let uri = path_to_file_uri(&abs)?;
        let _order = self.doc_tx_order.lock().await;
        let params = {
            let docs = self.docs.lock().await;
            docs.save(&uri)?;
            let mut params = json!({
                "textDocument": { "uri": uri }
            });
            if let Some(txt) = content {
                params["text"] = Value::String(txt.to_string());
            }
            params
        };
        self.send_notification("textDocument/didSave", Some(params))
            .await
    }

    pub async fn did_close(&self, relative_path: &str) -> StudioResult<bool> {
        let abs = validate_workspace_doc_path(&self.workspace_root, relative_path)?;
        let uri = path_to_file_uri(&abs)?;
        let _order = self.doc_tx_order.lock().await;
        let closed = {
            let mut docs = self.docs.lock().await;
            docs.close(&uri).is_some()
        };
        if !closed {
            return Ok(false);
        }
        self.send_notification(
            "textDocument/didClose",
            Some(json!({
                "textDocument": { "uri": uri }
            })),
        )
        .await?;
        Ok(true)
    }

    pub async fn document_version(&self, relative_path: &str) -> StudioResult<Option<i32>> {
        let abs = validate_workspace_doc_path(&self.workspace_root, relative_path)?;
        let uri = path_to_file_uri(&abs)?;
        Ok(self.docs.lock().await.get(&uri).map(|d| d.version))
    }

    pub fn document_uri(&self, relative_path: &str) -> StudioResult<String> {
        let abs = validate_workspace_doc_path(&self.workspace_root, relative_path)?;
        path_to_file_uri(&abs)
    }

    pub async fn all_document_versions(&self) -> std::collections::BTreeMap<String, i32> {
        self.docs.lock().await.all_versions()
    }

    /// Graceful LSP shutdown (`shutdown` request + `exit` notification), escalating to `kill` if needed.
    pub async fn shutdown(&self) {
        {
            let mut st = self.status.lock().await;
            if st.state == LspSessionState::Stopped || st.state == LspSessionState::Crashed {
                return;
            }
            st.state = LspSessionState::Stopping;
        }
        self.emit_status().await;

        if !self.has_exited.load(Ordering::SeqCst) {
            let _ = self
                .send_request("shutdown", None, Duration::from_secs(2))
                .await;
            let _ = self.send_notification("exit", None).await;
            let _ = tokio::time::timeout(Duration::from_millis(1500), self.exited.notified()).await;
        }

        if !self.has_exited.load(Ordering::SeqCst) {
            self.force_kill().await;
        }
    }

    async fn force_kill(&self) {
        if let Some(tx) = self.kill_tx.lock().await.take() {
            let _ = tx.send(());
        }
        let _ = tokio::time::timeout(Duration::from_secs(2), self.exited.notified()).await;
    }
}
