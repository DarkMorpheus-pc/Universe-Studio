use crate::web_preview::{LocalWebPreviewServer, WebPreviewLaunchResult};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use universe_blazeai::{
    ActiveStreamRegistry, BlazeApplyEditResult, BlazeEditPlanStore, BlazeEditPlanView,
    BlazeMotionCapabilities, ChatMessage, LlmBackendKind, LlmRuntimeStatus,
    WorkspaceContextInput, build_context_system_prompt, discover_capabilities,
    extract_edit_proposals, probe_llm_runtimes, resolve_llamacpp_url, resolve_ollama_url,
    select_persona, stream_chat_completion,
};
use universe_core::{
    StudioConfig, StudioError, StudioPaths, StudioResult, ToolProbeStatus, probe_environment,
};
use universe_debugger::{DebugManager, DebuggerSessionInfo, MiCommandResult};
use universe_designer::{
    AstNodeInfo, AstSyncOutcome, PreviewFramework, SyntaxEngine, SyntaxLanguage,
    SyntaxParseSnapshot, SyntaxSymbol, UiSchemaEnvelope, VisualDocument, parse_ui_schema,
    render_framework_preview_html, render_web_dom_preview_html, sync_code_to_document,
};
use universe_plugins::{
    CatalogPluginPack, DiscoveredPlugin, discover_plugins, install_catalog_pack,
    list_catalog_packs, set_plugin_enabled, uninstall_global_plugin,
};
use universe_toolchain::{
    ToolchainEntry, ToolchainTaskKind, ToolchainTaskResult, probe_toolchains,
    run_toolchain_task_with_profile,
};
use universe_fs::{
    CreateProjectRequest, FileContentResponse, FileTreeNode, OpenedProjectSnapshot,
    RecentProjectEntry, WorkspaceReplaceResult, WorkspaceSearchMatch, WorkspaceWatcher,
    create_project_on_disk, create_workspace_entry, delete_workspace_entry, load_recent_projects,
    open_project_from_disk, read_workspace_file, read_workspace_tree, rename_workspace_entry,
    replace_in_workspace_files, search_workspace_files, write_workspace_file,
};
use universe_git::{
    CheckpointInfo, DiffScope, FileDiff, GitStatusSummary, RestorePlan, RestoreResult, create_checkpoint, get_diff,
    get_status, list_checkpoints, plan_restore, restore_checkpoint,
};
use universe_lsp::{
    CargoWorkspaceInfo, LspCodeActionItem, LspCompletionRichItem, LspHoverResult, LspLocation,
    LspManager, LspPrepareRenameResult, LspServerSpec, LspSessionInfo, LspStartRequest,
    RustAnalyzerStatus, TsWorkspaceInfo, TypeScriptServerStatus, WorkspaceEditApplyResult,
    WorkspaceEditPlan, discover_cargo_workspace, discover_language_servers,
    discover_rust_analyzer, discover_ts_workspace, discover_typescript_server,
};
use universe_pty::{
    AiCommandDecision, PtyManager, PtySessionInfo, PtySpawnRequest, SessionOwner, ShellInfo,
    detect_shells, evaluate_ai_command,
};

pub struct StudioAppState {
    pub paths: StudioPaths,
    pub config: Mutex<StudioConfig>,
    pub active_workspace_root: Mutex<Option<PathBuf>>,
    pub watcher: Mutex<Option<WorkspaceWatcher>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheckResponse {
    pub app_name: String,
    pub version: String,
    pub config_dir: String,
    pub default_projects_dir: String,
    pub blazeai_motion_dir: String,
}

fn ensure_active_workspace(
    state: &State<'_, StudioAppState>,
    requested_root: &str,
) -> StudioResult<PathBuf> {
    let guard = state
        .active_workspace_root
        .lock()
        .map_err(|_| StudioError::Config("Workspace lock poisoned".into()))?;
    let active = guard
        .as_ref()
        .ok_or_else(|| StudioError::InvalidPath {
            path: requested_root.to_string(),
            reason: "No active workspace is open".into(),
        })?;
    let requested = std::fs::canonicalize(Path::new(requested_root))?;
    if &requested != active {
        return Err(StudioError::InvalidPath {
            path: requested_root.to_string(),
            reason: "Requested path does not match the active workspace root".into(),
        });
    }
    Ok(active.clone())
}

async fn activate_workspace_and_watch(
    app: &AppHandle,
    state: &State<'_, StudioAppState>,
    root_path: &Path,
) -> StudioResult<()> {
    let canon = std::fs::canonicalize(root_path)?;
    let previous = {
        let mut ws_guard = state
            .active_workspace_root
            .lock()
            .map_err(|_| StudioError::Config("Workspace lock poisoned".into()))?;
        let prev = ws_guard.clone();
        *ws_guard = Some(canon.clone());
        prev
    };
    if let Some(prev_root) = previous
        && prev_root != canon
        && let Some(lsp) = app.try_state::<LspManager>()
    {
        lsp.close_workspace(&prev_root).await;
    }
    let app_handle = app.clone();
    let new_watcher = WorkspaceWatcher::start(&canon, move |ev| {
        let _ = app_handle.emit("fs://changed", &ev);
    })?;
    let mut watch_guard = state
        .watcher
        .lock()
        .map_err(|_| StudioError::Config("Watcher lock poisoned".into()))?;
    *watch_guard = Some(new_watcher);
    Ok(())
}

#[tauri::command]
pub fn studio_health_check(state: State<'_, StudioAppState>) -> HealthCheckResponse {
    HealthCheckResponse {
        app_name: "Universe Motion Studio".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        config_dir: state.paths.config_dir.display().to_string(),
        default_projects_dir: state.paths.default_projects_dir.display().to_string(),
        blazeai_motion_dir: state.paths.blazeai_motion_dir.display().to_string(),
    }
}

#[tauri::command]
pub fn studio_get_config(state: State<'_, StudioAppState>) -> StudioResult<StudioConfig> {
    let guard = state
        .config
        .lock()
        .map_err(|_| StudioError::Config("Config state lock poisoned".into()))?;
    Ok(guard.clone())
}

#[tauri::command]
pub fn studio_save_config(
    state: State<'_, StudioAppState>,
    next_config: StudioConfig,
) -> StudioResult<()> {
    let mut guard = state
        .config
        .lock()
        .map_err(|_| StudioError::Config("Config state lock poisoned".into()))?;
    next_config.save(&state.paths.config_file())?;
    *guard = next_config;
    Ok(())
}

#[tauri::command]
pub async fn studio_pick_folder(app: AppHandle) -> StudioResult<Option<String>> {
    let picked = tokio::task::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
        .await
        .map_err(|e| StudioError::Process(format!("Folder dialog task failed: {e}")))?;

    Ok(picked.map(|fp| fp.to_string()))
}

#[tauri::command]
pub fn sdk_probe_environment() -> Vec<ToolProbeStatus> {
    probe_environment()
}

#[tauri::command]
pub fn project_list_recent(state: State<'_, StudioAppState>) -> StudioResult<Vec<RecentProjectEntry>> {
    load_recent_projects(&state.paths.recent_projects_file())
}

#[tauri::command]
pub async fn project_create(
    app: AppHandle,
    state: State<'_, StudioAppState>,
    request: CreateProjectRequest,
) -> StudioResult<OpenedProjectSnapshot> {
    let snapshot = create_project_on_disk(&request, &state.paths.recent_projects_file())?;
    activate_workspace_and_watch(&app, &state, Path::new(&snapshot.root_path)).await?;
    Ok(snapshot)
}

#[tauri::command]
pub async fn project_open(
    app: AppHandle,
    state: State<'_, StudioAppState>,
    root_path: String,
) -> StudioResult<OpenedProjectSnapshot> {
    let snapshot = open_project_from_disk(Path::new(&root_path), &state.paths.recent_projects_file())?;
    activate_workspace_and_watch(&app, &state, Path::new(&snapshot.root_path)).await?;
    Ok(snapshot)
}

#[tauri::command]
pub fn fs_read_tree(
    state: State<'_, StudioAppState>,
    root_path: String,
    max_depth: Option<usize>,
) -> StudioResult<Vec<FileTreeNode>> {
    let active = ensure_active_workspace(&state, &root_path)?;
    read_workspace_tree(&active, max_depth.unwrap_or(6))
}

#[tauri::command]
pub fn fs_read_file(
    state: State<'_, StudioAppState>,
    root_path: String,
    relative_path: String,
) -> StudioResult<FileContentResponse> {
    let active = ensure_active_workspace(&state, &root_path)?;
    read_workspace_file(&active, Path::new(&relative_path))
}

#[tauri::command]
pub fn fs_write_file(
    state: State<'_, StudioAppState>,
    root_path: String,
    relative_path: String,
    content: String,
) -> StudioResult<usize> {
    let active = ensure_active_workspace(&state, &root_path)?;
    write_workspace_file(&active, Path::new(&relative_path), &content)
}

#[tauri::command]
pub fn fs_create_entry(
    state: State<'_, StudioAppState>,
    root_path: String,
    relative_path: String,
    is_dir: bool,
) -> StudioResult<()> {
    let active = ensure_active_workspace(&state, &root_path)?;
    create_workspace_entry(&active, Path::new(&relative_path), is_dir)
}

#[tauri::command]
pub fn fs_rename_entry(
    state: State<'_, StudioAppState>,
    root_path: String,
    old_relative_path: String,
    new_relative_path: String,
) -> StudioResult<()> {
    let active = ensure_active_workspace(&state, &root_path)?;
    rename_workspace_entry(&active, Path::new(&old_relative_path), Path::new(&new_relative_path))
}

#[tauri::command]
pub fn fs_delete_entry(
    state: State<'_, StudioAppState>,
    root_path: String,
    relative_path: String,
) -> StudioResult<()> {
    let active = ensure_active_workspace(&state, &root_path)?;
    delete_workspace_entry(&active, Path::new(&relative_path))
}

#[tauri::command]
pub fn git_status(state: State<'_, StudioAppState>, repo_root: String) -> StudioResult<GitStatusSummary> {
    let active = ensure_active_workspace(&state, &repo_root)?;
    get_status(&active)
}

#[tauri::command]
pub fn git_diff(
    state: State<'_, StudioAppState>,
    repo_root: String,
    scope: DiffScope,
    path: Option<String>,
    max_lines_per_file: Option<usize>,
) -> StudioResult<Vec<FileDiff>> {
    let active = ensure_active_workspace(&state, &repo_root)?;
    get_diff(&active, scope, path.as_deref(), max_lines_per_file.unwrap_or(2000))
}

#[tauri::command]
pub fn git_create_checkpoint(
    state: State<'_, StudioAppState>,
    repo_root: String,
    label: String,
) -> StudioResult<CheckpointInfo> {
    let active = ensure_active_workspace(&state, &repo_root)?;
    create_checkpoint(&active, &label)
}

#[tauri::command]
pub fn git_list_checkpoints(
    state: State<'_, StudioAppState>,
    repo_root: String,
    limit: Option<usize>,
) -> StudioResult<Vec<CheckpointInfo>> {
    let active = ensure_active_workspace(&state, &repo_root)?;
    list_checkpoints(&active, limit.unwrap_or(50))
}

/// Read-only preview of a restore. Never changes anything.
#[tauri::command]
pub fn git_plan_restore(
    state: State<'_, StudioAppState>,
    repo_root: String,
    checkpoint_id: String,
) -> StudioResult<RestorePlan> {
    let active = ensure_active_workspace(&state, &repo_root)?;
    plan_restore(&active, &checkpoint_id)
}

/// Performs a restore. Requires `confirm == true` and the `plan_token` of a plan the user has seen;
/// there is deliberately NO IPC path that restores without both (and no AI-facing wrapper exists).
#[tauri::command]
pub fn git_restore_checkpoint(
    state: State<'_, StudioAppState>,
    repo_root: String,
    checkpoint_id: String,
    plan_token: String,
    confirm: bool,
) -> StudioResult<RestoreResult> {
    let active = ensure_active_workspace(&state, &repo_root)?;
    restore_checkpoint(&active, &checkpoint_id, &plan_token, confirm)
}

#[tauri::command]
pub fn lsp_discover_servers() -> StudioResult<Vec<LspServerSpec>> {
    discover_language_servers()
}

#[tauri::command]
pub async fn lsp_start_session(
    state: State<'_, StudioAppState>,
    lsp: State<'_, LspManager>,
    request: LspStartRequest,
) -> StudioResult<LspSessionInfo> {
    let active = ensure_active_workspace(&state, &request.workspace_root)?;
    let mut scoped = request;
    scoped.workspace_root = active.display().to_string();
    lsp.start_session(scoped).await
}

#[tauri::command]
pub async fn lsp_stop_session(
    lsp: State<'_, LspManager>,
    session_id: String,
) -> StudioResult<()> {
    lsp.stop_session(&session_id).await
}

#[tauri::command]
pub async fn lsp_session_status(
    lsp: State<'_, LspManager>,
    session_id: String,
) -> StudioResult<LspSessionInfo> {
    lsp.session_status(&session_id).await
}

#[tauri::command]
pub async fn lsp_list_sessions(lsp: State<'_, LspManager>) -> StudioResult<Vec<LspSessionInfo>> {
    Ok(lsp.list_sessions().await)
}

#[tauri::command]
pub async fn lsp_did_open(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    language_id: String,
    content: String,
) -> StudioResult<i32> {
    lsp.did_open(&session_id, &relative_path, &language_id, &content)
        .await
}

#[tauri::command]
pub async fn lsp_did_change(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    content: String,
    expected_version: Option<i32>,
) -> StudioResult<i32> {
    lsp.did_change(&session_id, &relative_path, &content, expected_version)
        .await
}

#[tauri::command]
pub async fn lsp_did_save(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    content: Option<String>,
) -> StudioResult<()> {
    lsp.did_save(&session_id, &relative_path, content.as_deref())
        .await
}

#[tauri::command]
pub async fn lsp_did_close(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
) -> StudioResult<bool> {
    lsp.did_close(&session_id, &relative_path).await
}

#[tauri::command]
pub async fn lsp_send_request(
    lsp: State<'_, LspManager>,
    session_id: String,
    method: String,
    params: Option<Value>,
    timeout_ms: Option<u64>,
) -> StudioResult<Value> {
    lsp.send_request(&session_id, &method, params, timeout_ms)
        .await
}

#[tauri::command]
pub fn lsp_discover_rust_analyzer() -> RustAnalyzerStatus {
    discover_rust_analyzer()
}

#[tauri::command]
pub fn lsp_discover_cargo_workspace(
    state: State<'_, StudioAppState>,
    workspace_root: String,
) -> StudioResult<CargoWorkspaceInfo> {
    let active = ensure_active_workspace(&state, &workspace_root)?;
    discover_cargo_workspace(&active)
}

#[tauri::command]
pub async fn lsp_ensure_rust_session(
    state: State<'_, StudioAppState>,
    lsp: State<'_, LspManager>,
    workspace_root: String,
    binary: String,
    user_approved: bool,
) -> StudioResult<LspSessionInfo> {
    let active = ensure_active_workspace(&state, &workspace_root)?;
    let cargo = discover_cargo_workspace(&active)?;
    let active_str = active.display().to_string();
    let initialization_options = if cargo.workspace_root != active_str
        && let Some(manifest) = cargo.manifest_path
    {
        Some(serde_json::json!({ "linkedProjects": [manifest] }))
    } else {
        None
    };
    lsp.ensure_ready_session(LspStartRequest {
        workspace_root: active_str,
        language_id: "rust".into(),
        binary,
        args: vec![],
        initialization_options,
        user_approved,
    })
    .await
}

#[tauri::command]
pub async fn lsp_completion(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    line: u32,
    character: u32,
) -> StudioResult<Vec<LspCompletionRichItem>> {
    lsp.completion(&session_id, &relative_path, line, character)
        .await
}

#[tauri::command]
pub async fn lsp_hover(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    line: u32,
    character: u32,
) -> StudioResult<Option<LspHoverResult>> {
    lsp.hover(&session_id, &relative_path, line, character)
        .await
}

#[tauri::command]
pub async fn lsp_definition(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    line: u32,
    character: u32,
) -> StudioResult<Vec<LspLocation>> {
    lsp.definition(&session_id, &relative_path, line, character)
        .await
}

#[tauri::command]
pub async fn lsp_references(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    line: u32,
    character: u32,
    include_declaration: Option<bool>,
) -> StudioResult<Vec<LspLocation>> {
    lsp.references(
        &session_id,
        &relative_path,
        line,
        character,
        include_declaration.unwrap_or(true),
    )
    .await
}

#[tauri::command]
pub async fn lsp_prepare_rename(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    line: u32,
    character: u32,
) -> StudioResult<LspPrepareRenameResult> {
    lsp.prepare_rename(&session_id, &relative_path, line, character)
        .await
}

#[tauri::command]
pub async fn lsp_rename_plan(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    line: u32,
    character: u32,
    new_name: String,
) -> StudioResult<WorkspaceEditPlan> {
    lsp.rename_plan(&session_id, &relative_path, line, character, &new_name)
        .await
}

#[tauri::command]
pub async fn lsp_code_actions(
    lsp: State<'_, LspManager>,
    session_id: String,
    relative_path: String,
    start_line: u32,
    start_character: u32,
    end_line: u32,
    end_character: u32,
) -> StudioResult<Vec<LspCodeActionItem>> {
    lsp.code_actions(
        &session_id,
        &relative_path,
        start_line,
        start_character,
        end_line,
        end_character,
    )
    .await
}

#[tauri::command]
pub async fn lsp_apply_workspace_edit(
    state: State<'_, StudioAppState>,
    lsp: State<'_, LspManager>,
    workspace_root: String,
    plan: WorkspaceEditPlan,
    confirm: bool,
) -> StudioResult<WorkspaceEditApplyResult> {
    let active = ensure_active_workspace(&state, &workspace_root)?;
    lsp.apply_registered_workspace_edit(&active, &plan, confirm)
        .await
}

#[tauri::command]
pub fn lsp_discover_typescript_server(workspace_root: Option<String>) -> TypeScriptServerStatus {
    let path = workspace_root.as_deref().map(Path::new);
    discover_typescript_server(path)
}

#[tauri::command]
pub fn lsp_discover_ts_workspace(
    state: State<'_, StudioAppState>,
    workspace_root: String,
) -> StudioResult<TsWorkspaceInfo> {
    let active = ensure_active_workspace(&state, &workspace_root)?;
    discover_ts_workspace(&active)
}

#[tauri::command]
pub async fn lsp_ensure_typescript_session(
    state: State<'_, StudioAppState>,
    lsp: State<'_, LspManager>,
    workspace_root: String,
    binary: String,
    user_approved: bool,
) -> StudioResult<LspSessionInfo> {
    let active = ensure_active_workspace(&state, &workspace_root)?;
    let ts_status = discover_typescript_server(Some(&active));
    let args = if ts_status.args.is_empty() {
        vec!["--stdio".into()]
    } else {
        ts_status.args
    };
    let initialization_options = ts_status
        .project_tsserver_lib
        .map(|lib| serde_json::json!({ "tsserver": { "path": lib } }));
    lsp.ensure_ready_session(LspStartRequest {
        workspace_root: active.display().to_string(),
        language_id: "typescript".into(),
        binary,
        args,
        initialization_options,
        user_approved,
    })
    .await
}

// ---------------------------------------------------------------------------------------------
// Terminal (real PTY). The user-facing commands only ever create/control USER sessions.
// ---------------------------------------------------------------------------------------------

#[tauri::command]
pub fn pty_detect_shells() -> Vec<ShellInfo> {
    detect_shells()
}

/// Opens a real shell. The working directory is ALWAYS the active project folder
/// (falls back to the user's home directory only when no project is open).
#[tauri::command]
pub fn pty_spawn(
    state: State<'_, StudioAppState>,
    pty: State<'_, PtyManager>,
    cols: u16,
    rows: u16,
    shell: Option<String>,
) -> StudioResult<PtySessionInfo> {
    let cwd = {
        let guard = state
            .active_workspace_root
            .lock()
            .map_err(|_| StudioError::Config("Workspace lock poisoned".into()))?;
        match guard.as_ref() {
            Some(root) => root.clone(),
            None => state
                .paths
                .default_projects_dir
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| state.paths.default_projects_dir.clone()),
        }
    };
    pty.spawn(
        &PtySpawnRequest {
            cwd: cwd.display().to_string(),
            cols,
            rows,
            shell,
        },
        SessionOwner::User,
    )
}

#[tauri::command]
pub fn pty_write(pty: State<'_, PtyManager>, session_id: String, data: String) -> StudioResult<()> {
    pty.write_user(&session_id, data.as_bytes())
}

#[tauri::command]
pub fn pty_resize(
    pty: State<'_, PtyManager>,
    session_id: String,
    cols: u16,
    rows: u16,
) -> StudioResult<()> {
    pty.resize_user(&session_id, cols, rows)
}

#[tauri::command]
pub fn pty_close(pty: State<'_, PtyManager>, session_id: String) -> StudioResult<()> {
    pty.close_user(&session_id)
}

#[tauri::command]
pub fn pty_list(pty: State<'_, PtyManager>) -> StudioResult<Vec<PtySessionInfo>> {
    pty.list()
}

/// Policy check for a command the AI wants to run. Never executes anything.
#[tauri::command]
pub fn ai_terminal_evaluate(permission_level: u8, command: String) -> AiCommandDecision {
    evaluate_ai_command(permission_level, &command)
}

#[tauri::command]
pub fn designer_validate_schema(raw_json: String) -> StudioResult<UiSchemaEnvelope> {
    parse_ui_schema(&raw_json)
}

#[tauri::command]
pub fn designer_sync_code_to_document(
    relative_path: String,
    source: String,
    current_document: VisualDocument,
) -> StudioResult<AstSyncOutcome> {
    sync_code_to_document(&relative_path, &source, &current_document)
}

#[tauri::command]
pub fn designer_render_web_preview(document: VisualDocument) -> String {
    render_web_dom_preview_html(&document)
}

#[tauri::command]
pub fn syntax_parse_document(
    state: State<'_, StudioAppState>,
    syntax: State<'_, SyntaxEngine>,
    workspace_root: Option<String>,
    relative_path: String,
    content: String,
) -> StudioResult<Option<SyntaxParseSnapshot>> {
    let Some(lang) = SyntaxLanguage::from_file_path(&relative_path) else {
        return Ok(None);
    };
    let doc_key = if let Some(ref root) = workspace_root {
        let active = ensure_active_workspace(&state, root)?;
        format!("{}::{}", active.display(), relative_path)
    } else {
        relative_path
    };
    syntax.parse_document(&doc_key, lang, &content).map(Some)
}

#[tauri::command]
pub fn syntax_enclosing_symbols(
    state: State<'_, StudioAppState>,
    syntax: State<'_, SyntaxEngine>,
    workspace_root: Option<String>,
    relative_path: String,
    line: usize,
    column: usize,
) -> StudioResult<Vec<SyntaxSymbol>> {
    let doc_key = if let Some(ref root) = workspace_root {
        let active = ensure_active_workspace(&state, root)?;
        format!("{}::{}", active.display(), relative_path)
    } else {
        relative_path
    };
    Ok(syntax.enclosing_symbols(&doc_key, line, column))
}

#[tauri::command]
pub fn syntax_node_at(
    state: State<'_, StudioAppState>,
    syntax: State<'_, SyntaxEngine>,
    workspace_root: Option<String>,
    relative_path: String,
    line: usize,
    column: usize,
) -> StudioResult<Option<AstNodeInfo>> {
    let doc_key = if let Some(ref root) = workspace_root {
        let active = ensure_active_workspace(&state, root)?;
        format!("{}::{}", active.display(), relative_path)
    } else {
        relative_path
    };
    Ok(syntax.node_at(&doc_key, line, column))
}

#[tauri::command]
pub fn blaze_motion_discover(
    state: State<'_, StudioAppState>,
) -> StudioResult<BlazeMotionCapabilities> {
    let cfg = state
        .config
        .lock()
        .map_err(|_| StudioError::Config("Config state lock poisoned".into()))?;
    discover_capabilities(&state.paths, &cfg)
}

#[tauri::command]
pub async fn blazeai_probe_runtimes(
    ollama_url: Option<String>,
    llamacpp_url: Option<String>,
) -> StudioResult<LlmRuntimeStatus> {
    Ok(probe_llm_runtimes(ollama_url.as_deref(), llamacpp_url.as_deref()).await)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BlazeChatStreamResult {
    pub request_id: String,
    pub persona_id: String,
    pub persona_name: String,
    pub model: String,
    pub full_text: String,
    pub proposed_edits: Vec<BlazeEditPlanView>,
}

#[tauri::command]
pub async fn blazeai_stream_chat(
    app: AppHandle,
    state: State<'_, StudioAppState>,
    streams: State<'_, ActiveStreamRegistry>,
    plans: State<'_, BlazeEditPlanStore>,
    request_id: String,
    backend: LlmBackendKind,
    endpoint_url: Option<String>,
    model: String,
    persona_id: String,
    permission_level: u8,
    history: Vec<ChatMessage>,
    prompt: String,
    workspace_root: Option<String>,
    workspace_context: WorkspaceContextInput,
) -> StudioResult<BlazeChatStreamResult> {
    let caps = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| StudioError::Config("Config state lock poisoned".into()))?;
        discover_capabilities(&state.paths, &cfg)?
    };
    let persona = select_persona(&caps.personas, Some(&persona_id));
    let active_persona_id = persona.map(|p| p.id.clone()).unwrap_or_else(|| "persephone".into());
    let active_persona_name = persona.map(|p| p.name.clone()).unwrap_or_else(|| "Persephone".into());

    let sys_prompt = build_context_system_prompt(persona, &caps.memory, &workspace_context, permission_level);
    let mut messages = Vec::with_capacity(history.len() + 2);
    messages.push(ChatMessage {
        role: "system".into(),
        content: sys_prompt,
    });
    for msg in history.into_iter().rev().take(12).collect::<Vec<_>>().into_iter().rev() {
        messages.push(msg);
    }
    messages.push(ChatMessage {
        role: "user".into(),
        content: prompt,
    });

    let base_url = match backend {
        LlmBackendKind::Ollama => resolve_ollama_url(endpoint_url.as_deref()),
        LlmBackendKind::LlamaCpp => resolve_llamacpp_url(endpoint_url.as_deref()),
    };

    let cancel_flag = streams.register(&request_id).await;
    let (tx, mut rx) = tokio::sync::mpsc::channel(64);
    let app_emit = app.clone();
    let emit_task = tauri::async_runtime::spawn(async move {
        while let Some(ev) = rx.recv().await {
            let _ = app_emit.emit("blazeai://token", &ev);
        }
    });

    let stream_res = stream_chat_completion(
        backend,
        &base_url,
        &model,
        messages,
        request_id.clone(),
        active_persona_id.clone(),
        cancel_flag,
        tx,
    )
    .await;

    streams.remove(&request_id).await;
    let _ = emit_task.await;
    let full_text = stream_res?;

    let mut proposed_edits = Vec::new();
    if permission_level >= 2 {
        if let Some(ref req_root) = workspace_root {
            if let Ok(root_path) = ensure_active_workspace(&state, req_root) {
                for (rel_path, new_content) in extract_edit_proposals(&full_text) {
                    if let Ok(plan) = plans.plan_edit(
                        &root_path,
                        &rel_path,
                        new_content,
                        format!("{active_persona_name} ({model}) tarafından önerilen değişiklik"),
                        model.clone(),
                        active_persona_id.clone(),
                    ) {
                        proposed_edits.push(plan);
                    }
                }
            }
        }
    }

    Ok(BlazeChatStreamResult {
        request_id,
        persona_id: active_persona_id,
        persona_name: active_persona_name,
        model,
        full_text,
        proposed_edits,
    })
}

#[tauri::command]
pub async fn blazeai_cancel_stream(
    streams: State<'_, ActiveStreamRegistry>,
    request_id: String,
) -> StudioResult<bool> {
    Ok(streams.cancel(&request_id).await)
}

#[tauri::command]
pub fn blazeai_plan_edit(
    state: State<'_, StudioAppState>,
    plans: State<'_, BlazeEditPlanStore>,
    workspace_root: String,
    relative_path: String,
    proposed_content: String,
    summary: String,
    model_name: String,
    persona_id: String,
) -> StudioResult<BlazeEditPlanView> {
    let root = ensure_active_workspace(&state, &workspace_root)?;
    plans.plan_edit(
        &root,
        &relative_path,
        proposed_content,
        summary,
        model_name,
        persona_id,
    )
}

#[tauri::command]
pub fn blazeai_apply_edit(
    state: State<'_, StudioAppState>,
    plans: State<'_, BlazeEditPlanStore>,
    workspace_root: String,
    plan_token: String,
    permission_level: u8,
    user_approved: bool,
    checkpoint_label: Option<String>,
) -> StudioResult<BlazeApplyEditResult> {
    let root = ensure_active_workspace(&state, &workspace_root)?;
    plans.apply_edit(
        &root,
        &plan_token,
        permission_level,
        user_approved,
        checkpoint_label.as_deref(),
    )
}

#[tauri::command]
pub fn blazeai_discard_edit(
    plans: State<'_, BlazeEditPlanStore>,
    plan_token: String,
) -> bool {
    plans.discard_plan(&plan_token)
}

#[tauri::command]
pub fn designer_render_framework_preview(
    document: VisualDocument,
    framework: String,
) -> StudioResult<String> {
    let fw = PreviewFramework::from_str_lossy(&framework);
    Ok(render_framework_preview_html(&document, fw))
}

#[tauri::command]
pub fn toolchain_probe() -> Vec<ToolchainEntry> {
    probe_toolchains()
}

#[tauri::command]
pub async fn toolchain_run_task(
    app: AppHandle,
    state: State<'_, StudioAppState>,
    workspace_root: String,
    framework: String,
    task: ToolchainTaskKind,
    task_id: String,
    release_profile: Option<bool>,
) -> StudioResult<ToolchainTaskResult> {
    let root = ensure_active_workspace(&state, &workspace_root)?;
    let (tx, mut rx) = tokio::sync::mpsc::channel(128);
    let app_emit = app.clone();
    let emit_task = tauri::async_runtime::spawn(async move {
        while let Some(ev) = rx.recv().await {
            let _ = app_emit.emit("toolchain://output", &ev);
        }
    });
    let res = run_toolchain_task_with_profile(
        &root,
        &framework,
        task,
        release_profile.unwrap_or(false),
        task_id,
        Some(tx),
    )
    .await;
    let _ = emit_task.await;
    res
}

#[tauri::command]
pub fn plugins_list(
    state: State<'_, StudioAppState>,
    workspace_root: Option<String>,
) -> StudioResult<Vec<DiscoveredPlugin>> {
    let ws = match workspace_root {
        Some(ref r) if !r.trim().is_empty() => Some(ensure_active_workspace(&state, r)?),
        _ => None,
    };
    discover_plugins(&state.paths, ws.as_deref())
}

#[tauri::command]
pub fn plugins_toggle(
    state: State<'_, StudioAppState>,
    plugin_id: String,
    enabled: bool,
) -> StudioResult<bool> {
    set_plugin_enabled(&state.paths, &plugin_id, enabled)
}

#[tauri::command]
pub async fn debug_start_session(
    state: State<'_, StudioAppState>,
    debug: State<'_, DebugManager>,
    workspace_root: String,
    relative_binary: String,
    user_approved: bool,
) -> StudioResult<DebuggerSessionInfo> {
    let root = ensure_active_workspace(&state, &workspace_root)?;
    debug.start_session(&root, &relative_binary, user_approved).await
}

#[tauri::command]
pub async fn debug_set_breakpoint(
    debug: State<'_, DebugManager>,
    session_id: String,
    file: String,
    line: usize,
) -> StudioResult<MiCommandResult> {
    debug.set_breakpoint(&session_id, &file, line).await
}

#[tauri::command]
pub async fn debug_run(
    debug: State<'_, DebugManager>,
    session_id: String,
) -> StudioResult<MiCommandResult> {
    debug.run(&session_id).await
}

#[tauri::command]
pub async fn debug_continue(
    debug: State<'_, DebugManager>,
    session_id: String,
) -> StudioResult<MiCommandResult> {
    debug.continue_exec(&session_id).await
}

#[tauri::command]
pub async fn debug_step_over(
    debug: State<'_, DebugManager>,
    session_id: String,
) -> StudioResult<MiCommandResult> {
    debug.step_over(&session_id).await
}

#[tauri::command]
pub async fn debug_stack_frames(
    debug: State<'_, DebugManager>,
    session_id: String,
) -> StudioResult<MiCommandResult> {
    debug.stack_frames(&session_id).await
}

#[tauri::command]
pub async fn debug_evaluate(
    debug: State<'_, DebugManager>,
    session_id: String,
    expr: String,
) -> StudioResult<MiCommandResult> {
    debug.evaluate(&session_id, &expr).await
}

#[tauri::command]
pub async fn debug_stop_session(
    debug: State<'_, DebugManager>,
    session_id: String,
) -> StudioResult<()> {
    debug.stop_session(&session_id).await
}

fn is_forbidden_secret_path(path: &Path) -> bool {
    for comp in path.components() {
        let seg = comp.as_os_str().to_string_lossy();
        if matches!(
            seg.as_ref(),
            ".blaze-signing" | "blazeai_secrets.json" | ".gnupg" | ".ssh"
        ) {
            return true;
        }
    }
    let raw = path.to_string_lossy();
    raw.contains(".blaze-signing")
        || raw.contains("blazeai_secrets.json")
        || raw.contains("/.gnupg")
        || raw.contains("/.ssh")
        || raw.ends_with(".gnupg")
        || raw.ends_with(".ssh")
}

fn validate_external_dialog_path(path: &Path, existing: bool) -> StudioResult<PathBuf> {
    let path_str = path.display().to_string();
    if is_forbidden_secret_path(path) {
        return Err(StudioError::InvalidPath {
            path: path_str,
            reason: "Gizli anahtar ve kasa dizinlerine erişim güvenlik politikası gereği engellendi.".into(),
        });
    }
    let canon = if existing {
        std::fs::canonicalize(path).map_err(|e| StudioError::InvalidPath {
            path: path_str.clone(),
            reason: format!("Dosya yolu doğrulanamadı: {e}"),
        })?
    } else {
        let parent = path.parent().ok_or_else(|| StudioError::InvalidPath {
            path: path_str.clone(),
            reason: "Geçersiz üst dizin.".into(),
        })?;
        let canon_parent = std::fs::canonicalize(parent).map_err(|e| StudioError::InvalidPath {
            path: path_str.clone(),
            reason: format!("Üst dizin doğrulanamadı: {e}"),
        })?;
        let name = path.file_name().ok_or_else(|| StudioError::InvalidPath {
            path: path_str.clone(),
            reason: "Geçersiz dosya adı.".into(),
        })?;
        canon_parent.join(name)
    };
    if is_forbidden_secret_path(&canon) {
        return Err(StudioError::InvalidPath {
            path: path_str,
            reason: "Hedef yol gizli anahtar/kasa dizinine çözümleniyor; işlem engellendi.".into(),
        });
    }
    Ok(canon)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PickedExternalFile {
    pub full_path: String,
    pub file_name: String,
    pub content: String,
}

#[tauri::command]
pub async fn studio_pick_file(app: AppHandle) -> StudioResult<Option<PickedExternalFile>> {
    let picked = tokio::task::spawn_blocking(move || app.dialog().file().blocking_pick_file())
        .await
        .map_err(|e| StudioError::Process(format!("Dosya seçme penceresi hatası: {e}")))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let path_str = fp.to_string();
    let path = PathBuf::from(&path_str);
    let meta = std::fs::symlink_metadata(&path)?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(StudioError::InvalidPath {
            path: path_str,
            reason: "Sembolik bağ veya özel dosyalar doğrudan açılamaz.".into(),
        });
    }
    let canon = validate_external_dialog_path(&path, true)?;
    if meta.len() > 4 * 1024 * 1024 {
        return Err(StudioError::InvalidPath {
            path: path_str,
            reason: "Dosya boyutu 4 MB editör sınırını aşıyor.".into(),
        });
    }
    let content = {
        use std::io::Read;
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(libc::O_NOFOLLOW);
        }
        let mut f = opts.open(&canon).map_err(|e| StudioError::InvalidPath {
            path: path_str.clone(),
            reason: format!("Dosya açılamadı: {e}"),
        })?;
        let mut s = String::new();
        f.read_to_string(&mut s).map_err(|e| StudioError::InvalidPath {
            path: path_str.clone(),
            reason: format!("UTF-8 metin dosyası okunamadı: {e}"),
        })?;
        s
    };
    let file_name = canon
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "untitled.txt".into());

    Ok(Some(PickedExternalFile {
        full_path: canon.display().to_string(),
        file_name,
        content,
    }))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedFileAsResult {
    pub saved_path: String,
    pub file_name: String,
    pub bytes_written: usize,
}

#[tauri::command]
pub async fn studio_save_file_as(
    app: AppHandle,
    default_name: String,
    content: String,
) -> StudioResult<Option<SavedFileAsResult>> {
    let clean_name = default_name
        .rsplit('/')
        .next()
        .unwrap_or(&default_name)
        .to_string();
    let picked = tokio::task::spawn_blocking(move || {
        app.dialog()
            .file()
            .set_file_name(&clean_name)
            .blocking_save_file()
    })
    .await
    .map_err(|e| StudioError::Process(format!("Farklı Kaydet penceresi hatası: {e}")))?;

    let Some(fp) = picked else {
        return Ok(None);
    };
    let path_str = fp.to_string();
    let path = PathBuf::from(&path_str);
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() {
            return Err(StudioError::InvalidPath {
                path: path_str,
                reason: "Sembolik bağ üzerine Farklı Kaydet yapılamaz.".into(),
            });
        }
    }
    let canon = validate_external_dialog_path(&path, false)?;
    if let Ok(meta) = std::fs::symlink_metadata(&canon) {
        if meta.file_type().is_symlink() {
            return Err(StudioError::InvalidPath {
                path: path_str,
                reason: "Sembolik bağ üzerine Farklı Kaydet yapılamaz.".into(),
            });
        }
    }
    let bytes_written = content.len();
    {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(libc::O_NOFOLLOW);
        }
        let mut f = opts.open(&canon)?;
        f.write_all(content.as_bytes())?;
    }
    let file_name = canon
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "saved.txt".into());

    Ok(Some(SavedFileAsResult {
        saved_path: canon.display().to_string(),
        file_name,
        bytes_written,
    }))
}

#[tauri::command]
pub fn studio_quit_app(app: AppHandle) {
    app.exit(0);
}

#[tauri::command]
pub async fn studio_launch_web_preview(
    state: State<'_, StudioAppState>,
    web_server: State<'_, LocalWebPreviewServer>,
    workspace_root: String,
    relative_entry: String,
    open_external_browser: bool,
) -> StudioResult<WebPreviewLaunchResult> {
    let root = ensure_active_workspace(&state, &workspace_root)?;
    web_server
        .serve_and_launch(&root, &relative_entry, open_external_browser)
        .await
}

#[tauri::command]
pub fn fs_search_in_files(
    state: State<'_, StudioAppState>,
    root_path: String,
    query: String,
    case_sensitive: bool,
    max_results: Option<usize>,
) -> StudioResult<Vec<WorkspaceSearchMatch>> {
    let root = ensure_active_workspace(&state, &root_path)?;
    search_workspace_files(&root, &query, case_sensitive, max_results.unwrap_or(300))
}

#[tauri::command]
pub fn fs_replace_in_files(
    state: State<'_, StudioAppState>,
    root_path: String,
    query: String,
    replacement: String,
    case_sensitive: bool,
) -> StudioResult<WorkspaceReplaceResult> {
    let root = ensure_active_workspace(&state, &root_path)?;
    replace_in_workspace_files(&root, &query, &replacement, case_sensitive)
}

#[tauri::command]
pub fn plugins_catalog_list(
    state: State<'_, StudioAppState>,
    workspace_root: Option<String>,
) -> StudioResult<Vec<CatalogPluginPack>> {
    let ws = match workspace_root {
        Some(ref r) if !r.trim().is_empty() => Some(ensure_active_workspace(&state, r)?),
        _ => None,
    };
    list_catalog_packs(&state.paths, ws.as_deref())
}

#[tauri::command]
pub fn plugins_install_catalog(
    state: State<'_, StudioAppState>,
    plugin_id: String,
) -> StudioResult<DiscoveredPlugin> {
    install_catalog_pack(&state.paths, &plugin_id)
}

#[tauri::command]
pub fn plugins_uninstall_global(
    state: State<'_, StudioAppState>,
    plugin_id: String,
) -> StudioResult<bool> {
    uninstall_global_plugin(&state.paths, &plugin_id)
}
