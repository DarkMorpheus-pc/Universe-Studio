use crate::features::{
    DEFAULT_PLAN_TTL, LspCodeActionItem, LspCompletionRichItem, LspHoverResult, LspLocation,
    LspPrepareRenameResult, WorkspaceEditApplyResult, WorkspaceEditPlan, WorkspaceEditPlanStore,
    parse_code_actions_response_with_store, parse_completion_response, parse_hover_response,
    parse_locations_response, parse_prepare_rename_response, plan_workspace_edit_with_hashes,
};
use crate::security::validate_server_launch;
use crate::session::{
    DEFAULT_REQUEST_TIMEOUT, LspEvent, LspEventSink, LspSession, LspSessionInfo, LspSessionState,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Mutex;
use universe_core::{StudioError, StudioResult};

pub const MAX_LSP_SESSIONS: usize = 8;

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LspStartRequest {
    pub workspace_root: String,
    pub language_id: String,
    pub binary: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub initialization_options: Option<Value>,
    pub user_approved: bool,
}

pub struct LspManager {
    sessions: Mutex<HashMap<String, Arc<LspSession>>>,
    plan_store: WorkspaceEditPlanStore,
    emitter: LspEventSink,
}

impl LspManager {
    pub fn new(emitter: LspEventSink) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            plan_store: WorkspaceEditPlanStore::default(),
            emitter,
        }
    }

    pub async fn start_session(&self, req: LspStartRequest) -> StudioResult<LspSessionInfo> {
        let launch = validate_server_launch(
            Path::new(&req.workspace_root),
            &req.language_id,
            &req.binary,
            &req.args,
            req.user_approved,
        )?;

        {
            let guard = self.sessions.lock().await;
            if guard.len() >= MAX_LSP_SESSIONS {
                return Err(StudioError::Lsp(format!(
                    "Maximum active LSP session limit ({MAX_LSP_SESSIONS}) reached"
                )));
            }
        }

        let id = format!("lsp-{}", uuid::Uuid::new_v4().simple());
        let session = LspSession::spawn_and_initialize(
            id.clone(),
            launch,
            req.language_id,
            req.initialization_options,
            Arc::clone(&self.emitter),
            DEFAULT_REQUEST_TIMEOUT,
        )
        .await?;

        let info = session.info().await;
        self.sessions.lock().await.insert(id, session);
        Ok(info)
    }

    /// Reuses an already-Ready session for `(workspace_root, language_id)` to avoid expensive
    /// restarts in multi-crate / large workspaces, or starts a new approved session.
    pub async fn ensure_ready_session(&self, req: LspStartRequest) -> StudioResult<LspSessionInfo> {
        if !req.user_approved {
            return Err(StudioError::Lsp(
                "LSP sunucusu kullanıcı onayı olmadan başlatılamaz (userApproved=true gerekir)".into(),
            ));
        }
        let canon_ws = std::fs::canonicalize(Path::new(&req.workspace_root)).unwrap_or_else(|_| {
            Path::new(&req.workspace_root).to_path_buf()
        });
        let existing: Vec<Arc<LspSession>> = self.sessions.lock().await.values().cloned().collect();
        for s in existing {
            if s.workspace_root == canon_ws && s.language_id == req.language_id {
                let info = s.info().await;
                if info.state == LspSessionState::Ready || info.state == LspSessionState::Starting {
                    return Ok(info);
                }
            }
        }
        self.start_session(req).await
    }

    async fn get_session(&self, session_id: &str) -> StudioResult<Arc<LspSession>> {
        self.sessions
            .lock()
            .await
            .get(session_id)
            .cloned()
            .ok_or_else(|| StudioError::NotFound(format!("LSP session not found: {session_id}")))
    }

    pub async fn stop_session(&self, session_id: &str) -> StudioResult<()> {
        let sess = self.sessions.lock().await.remove(session_id);
        match sess {
            Some(s) => {
                s.shutdown().await;
                Ok(())
            }
            None => Err(StudioError::NotFound(format!("LSP session not found: {session_id}"))),
        }
    }

    pub async fn close_workspace(&self, workspace_root: &Path) -> usize {
        let canon = std::fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
        let to_stop: Vec<Arc<LspSession>> = {
            let mut guard = self.sessions.lock().await;
            let keys: Vec<String> = guard
                .iter()
                .filter(|(_, s)| s.workspace_root == canon || s.workspace_root.starts_with(&canon))
                .map(|(k, _)| k.clone())
                .collect();
            keys.into_iter().filter_map(|k| guard.remove(&k)).collect()
        };
        let count = to_stop.len();
        for s in to_stop {
            s.shutdown().await;
        }
        count
    }

    pub async fn shutdown_all(&self) {
        let all: Vec<Arc<LspSession>> = {
            let mut guard = self.sessions.lock().await;
            guard.drain().map(|(_, v)| v).collect()
        };
        for s in all {
            s.shutdown().await;
        }
    }

    pub async fn list_sessions(&self) -> Vec<LspSessionInfo> {
        let sessions: Vec<Arc<LspSession>> = self.sessions.lock().await.values().cloned().collect();
        let mut out = Vec::with_capacity(sessions.len());
        for s in sessions {
            out.push(s.info().await);
        }
        out
    }

    pub async fn session_status(&self, session_id: &str) -> StudioResult<LspSessionInfo> {
        Ok(self.get_session(session_id).await?.info().await)
    }

    pub async fn did_open(
        &self,
        session_id: &str,
        relative_path: &str,
        language_id: &str,
        content: &str,
    ) -> StudioResult<i32> {
        self.get_session(session_id)
            .await?
            .did_open(relative_path, language_id, content)
            .await
    }

    pub async fn did_change(
        &self,
        session_id: &str,
        relative_path: &str,
        content: &str,
        expected_version: Option<i32>,
    ) -> StudioResult<i32> {
        self.get_session(session_id)
            .await?
            .did_change(relative_path, content, expected_version)
            .await
    }

    pub async fn did_save(
        &self,
        session_id: &str,
        relative_path: &str,
        content: Option<&str>,
    ) -> StudioResult<()> {
        self.get_session(session_id)
            .await?
            .did_save(relative_path, content)
            .await
    }

    pub async fn did_close(&self, session_id: &str, relative_path: &str) -> StudioResult<bool> {
        self.get_session(session_id)
            .await?
            .did_close(relative_path)
            .await
    }

    pub async fn send_request(
        &self,
        session_id: &str,
        method: &str,
        params: Option<Value>,
        timeout_ms: Option<u64>,
    ) -> StudioResult<Value> {
        let timeout = timeout_ms
            .map(Duration::from_millis)
            .unwrap_or(DEFAULT_REQUEST_TIMEOUT);
        self.get_session(session_id)
            .await?
            .send_request(method, params, timeout)
            .await
    }

    pub async fn document_version(&self, session_id: &str, relative_path: &str) -> StudioResult<Option<i32>> {
        self.get_session(session_id)
            .await?
            .document_version(relative_path)
            .await
    }

    pub async fn completion(
        &self,
        session_id: &str,
        relative_path: &str,
        line: u32,
        character: u32,
    ) -> StudioResult<Vec<LspCompletionRichItem>> {
        let sess = self.get_session(session_id).await?;
        let uri = sess.document_uri(relative_path)?;
        let raw = sess
            .send_request(
                "textDocument/completion",
                Some(json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line, "character": character }
                })),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(parse_completion_response(&raw))
    }

    pub async fn hover(
        &self,
        session_id: &str,
        relative_path: &str,
        line: u32,
        character: u32,
    ) -> StudioResult<Option<LspHoverResult>> {
        let sess = self.get_session(session_id).await?;
        let uri = sess.document_uri(relative_path)?;
        let raw = sess
            .send_request(
                "textDocument/hover",
                Some(json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line, "character": character }
                })),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(parse_hover_response(&raw))
    }

    pub async fn definition(
        &self,
        session_id: &str,
        relative_path: &str,
        line: u32,
        character: u32,
    ) -> StudioResult<Vec<LspLocation>> {
        let sess = self.get_session(session_id).await?;
        let uri = sess.document_uri(relative_path)?;
        let raw = sess
            .send_request(
                "textDocument/definition",
                Some(json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line, "character": character }
                })),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(parse_locations_response(&sess.workspace_root, &raw))
    }

    pub async fn references(
        &self,
        session_id: &str,
        relative_path: &str,
        line: u32,
        character: u32,
        include_declaration: bool,
    ) -> StudioResult<Vec<LspLocation>> {
        let sess = self.get_session(session_id).await?;
        let uri = sess.document_uri(relative_path)?;
        let raw = sess
            .send_request(
                "textDocument/references",
                Some(json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line, "character": character },
                    "context": { "includeDeclaration": include_declaration }
                })),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(parse_locations_response(&sess.workspace_root, &raw))
    }

    pub async fn prepare_rename(
        &self,
        session_id: &str,
        relative_path: &str,
        line: u32,
        character: u32,
    ) -> StudioResult<LspPrepareRenameResult> {
        let sess = self.get_session(session_id).await?;
        let uri = sess.document_uri(relative_path)?;
        let raw = sess
            .send_request(
                "textDocument/prepareRename",
                Some(json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line, "character": character }
                })),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        Ok(parse_prepare_rename_response(&raw))
    }

    async fn workspace_doc_versions(&self, workspace_root: &Path) -> BTreeMap<String, i32> {
        let canon = std::fs::canonicalize(workspace_root).unwrap_or_else(|_| workspace_root.to_path_buf());
        let sessions: Vec<Arc<LspSession>> = self.sessions.lock().await.values().cloned().collect();
        let mut out = BTreeMap::new();
        for s in sessions {
            if s.workspace_root == canon || s.workspace_root.starts_with(&canon) {
                for (path, ver) in s.all_document_versions().await {
                    out.insert(path, ver);
                }
            }
        }
        out
    }

    pub async fn rename_plan(
        &self,
        session_id: &str,
        relative_path: &str,
        line: u32,
        character: u32,
        new_name: &str,
    ) -> StudioResult<WorkspaceEditPlan> {
        let sess = self.get_session(session_id).await?;
        let uri = sess.document_uri(relative_path)?;
        let raw = sess
            .send_request(
                "textDocument/rename",
                Some(json!({
                    "textDocument": { "uri": uri },
                    "position": { "line": line, "character": character },
                    "newName": new_name
                })),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        if raw.is_null() {
            return Err(StudioError::Lsp("Bu konum için rename sonucu üretilmedi".into()));
        }
        let (plan, hashes) = plan_workspace_edit_with_hashes(&sess.workspace_root, &raw)?;
        let vers = self.workspace_doc_versions(&sess.workspace_root).await;
        Ok(self.plan_store.register(plan, hashes, vers, DEFAULT_PLAN_TTL))
    }

    pub async fn code_actions(
        &self,
        session_id: &str,
        relative_path: &str,
        start_line: u32,
        start_character: u32,
        end_line: u32,
        end_character: u32,
    ) -> StudioResult<Vec<LspCodeActionItem>> {
        let sess = self.get_session(session_id).await?;
        let uri = sess.document_uri(relative_path)?;
        let raw = sess
            .send_request(
                "textDocument/codeAction",
                Some(json!({
                    "textDocument": { "uri": uri },
                    "range": {
                        "start": { "line": start_line, "character": start_character },
                        "end": { "line": end_line, "character": end_character }
                    },
                    "context": { "diagnostics": [] }
                })),
                DEFAULT_REQUEST_TIMEOUT,
            )
            .await?;
        let vers = self.workspace_doc_versions(&sess.workspace_root).await;
        parse_code_actions_response_with_store(
            &sess.workspace_root,
            &raw,
            Some((&self.plan_store, &vers)),
        )
    }

    pub async fn apply_registered_workspace_edit(
        &self,
        workspace_root: &Path,
        plan: &WorkspaceEditPlan,
        confirm: bool,
    ) -> StudioResult<WorkspaceEditApplyResult> {
        let vers = self.workspace_doc_versions(workspace_root).await;
        self.plan_store
            .consume_and_apply(workspace_root, plan, &vers, confirm)
    }
}

pub fn noop_emitter() -> LspEventSink {
    Arc::new(|_ev: LspEvent| {})
}
