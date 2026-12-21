export interface StudioHealthCheck {
  appName: string;
  version: string;
  configDir: string;
  defaultProjectsDir: string;
  blazeaiMotionDir: string;
}

export interface StudioConfig {
  uiFont: string;
  monoFont: string;
  editorFontSize: number;
  snapToGrid: boolean;
  defaultAiModel: string;
  defaultAiPermissionLevel: number;
  ollamaEndpoint: string;
  blazeaiMemoryEnabled: boolean;
}

export interface ToolProbeStatus {
  id: string;
  name: string;
  installed: boolean;
  version: string | null;
  binaryPath: string | null;
}

export interface BlazeModelDescriptor {
  id: string;
  displayName: string;
  source: 'blazeMotionLocal' | 'apiProvider';
  provider: string;
  available: boolean;
}

export interface BlazePersonaDescriptor {
  id: string;
  name: string;
  tagline: string;
  hasDiskSoul: boolean;
  hasGrowthLog: boolean;
  systemPromptPreview: string;
}

export interface BlazeMotionCapabilities {
  blazeaiDirExists: boolean;
  ollamaRuntimeDetected: boolean;
  localModels: BlazeModelDescriptor[];
  apiModels: BlazeModelDescriptor[];
  personas: BlazePersonaDescriptor[];
  memory: {
    memoryAvailable: boolean;
    wikiIndexAvailable: boolean;
    memoryPreview: string | null;
  };
}

export interface LlmRuntimeStatus {
  ollamaOnline: boolean;
  ollamaUrl: string;
  ollamaModels: string[];
  llamacppOnline: boolean;
  llamacppUrl: string;
  llamacppModels: string[];
}

export interface BlazeStreamTokenEvent {
  requestId: string;
  delta: string;
  done: boolean;
  model: string;
  personaId: string;
}

export interface BlazeEditDiffLine {
  kind: 'context' | 'add' | 'remove';
  oldLineNumber?: number;
  newLineNumber?: number;
  content: string;
}

export interface BlazeEditPlanView {
  planToken: string;
  targetFilePath: string;
  summary: string;
  modelName: string;
  personaId: string;
  fileExistsOnDisk: boolean;
  diffLines: BlazeEditDiffLine[];
  proposedContent: string;
}

export interface BlazeApplyEditResult {
  applied: boolean;
  targetFilePath: string;
  checkpointShortOid: string | null;
  bytesWritten: number;
}

export interface ToolchainEntry {
  id: string;
  name: string;
  binaryPath: string | null;
  version: string | null;
  available: boolean;
}

export interface ToolchainTaskResult {
  taskId: string;
  commandDisplay: string;
  exitCode: number | null;
  success: boolean;
  durationMs: number;
  outputLines: string[];
}

export interface DiscoveredPlugin {
  manifest: {
    id: string;
    name: string;
    version: string;
    description: string;
    author: string;
    permissions: string[];
    contributedCommands: string[];
  };
  source: 'global' | 'workspace';
  enabled: boolean;
  manifestPath: string;
}

export interface DebuggerSessionInfo {
  sessionId: string;
  binaryPath: string;
  gdbPath: string;
}

export interface MiCommandResult {
  className: string;
  payload: string;
}

export interface PickedExternalFile {
  fullPath: string;
  fileName: string;
  content: string;
}

export interface SavedFileAsResult {
  savedPath: string;
  fileName: string;
  bytesWritten: number;
}

export interface WebPreviewLaunchResult {
  url: string;
  port: number;
  openedInBrowser: boolean;
  browserMessage: string;
  previewToken: string;
}

export interface PickedAssetResult {
  relativePath: string;
  workspaceRelPath: string;
  copiedIntoProject: boolean;
  fileName: string;
}

export interface WorkspaceSearchMatch {
  path: string;
  line: number;
  column: number;
  preview: string;
}

export interface WorkspaceReplaceResult {
  filesModified: number;
  replacementsCount: number;
}

export interface CatalogPluginPack {
  manifest: DiscoveredPlugin['manifest'];
  category: string;
  installed: boolean;
}

export interface BlazeChatStreamResult {
  requestId: string;
  personaId: string;
  personaName: string;
  model: string;
  fullText: string;
  proposedEdits: BlazeEditPlanView[];
}

export interface FileTreeNode {
  name: string;
  path: string;
  isDir: boolean;
  children: FileTreeNode[];
}

export interface FileContentResponse {
  path: string;
  content: string;
  bytes: number;
}

export interface RecentProjectEntry {
  name: string;
  path: string;
  framework: string;
  stage: string;
  lastOpenedUtc: string;
}

export interface OpenedProjectSnapshot {
  name: string;
  rootPath: string;
  packageId: string | null;
  framework: string | null;
  stage: string | null;
  tree: FileTreeNode[];
  schemaRaw: string | null;
}

export interface CreateProjectDiskRequest {
  name: string;
  parentDir: string;
  packageId: string;
  framework: string;
  stage: string;
  files: Array<{ path: string; content: string }>;
}

export interface FsWatchEvent {
  kind: 'create' | 'modify' | 'remove';
  paths: string[];
}

export type ChangeKind = 'added' | 'modified' | 'deleted' | 'renamed' | 'typeChange';
export type CheckpointKind = 'manual' | 'preRestore' | 'auto';
export type DiffScope = 'unstaged' | 'staged' | 'head';

export interface SkippedItem {
  path: string;
  reason: string;
}

/** A Blaze checkpoint: a snapshot stored under refs/blaze/checkpoints/ (NOT a branch commit). */
export interface CheckpointInfo {
  id: string;
  refName: string;
  oid: string;
  shortOid: string;
  label: string;
  kind: CheckpointKind;
  createdUtc: string;
  headOid: string | null;
  branch: string | null;
  fileCount: number;
  skipped: SkippedItem[];
  skippedTotal: number;
  partial: boolean;
  indexCaptured: boolean;
}

export interface GitStatusEntry {
  path: string;
  index: ChangeKind | null;
  worktree: ChangeKind | null;
  untracked: boolean;
  conflicted: boolean;
}

export interface GitStatusSummary {
  isRepo: boolean;
  branch: string | null;
  headOid: string | null;
  unborn: boolean;
  entries: GitStatusEntry[];
  staged: number;
  unstaged: number;
  deleted: number;
  untracked: number;
  conflicted: number;
  nestedRepos: string[];
  checkpointCount: number;
}

export interface DiffLine {
  origin: '+' | '-' | ' ';
  content: string;
  oldLineno: number | null;
  newLineno: number | null;
}

export interface DiffHunk {
  header: string;
  lines: DiffLine[];
}

export interface FileDiff {
  path: string;
  oldPath: string | null;
  status: ChangeKind;
  isBinary: boolean;
  additions: number;
  deletions: number;
  hunks: DiffHunk[];
  truncated: boolean;
}

export interface RestoreChange {
  path: string;
  action: 'write' | 'delete';
}

export interface RestorePlan {
  checkpoint: CheckpointInfo;
  changes: RestoreChange[];
  blockers: string[];
  warnings: string[];
  planToken: string;
  indexWillBeRestored: boolean;
  headMatches: boolean;
}

export interface RestoreResult {
  preRestoreCheckpoint: CheckpointInfo;
  applied: number;
  indexRestored: boolean;
  warnings: string[];
}

export interface ShellInfo {
  name: string;
  path: string;
  isDefault: boolean;
}

export interface PtySessionInfo {
  sessionId: string;
  shell: string;
  shellPath: string;
  cwd: string;
  cols: number;
  rows: number;
  owner: 'user' | 'ai';
  pid: number | null;
}

export interface PtyOutputEvent {
  type: 'output';
  sessionId: string;
  dataBase64: string;
}

export interface PtyExitEvent {
  type: 'exit';
  sessionId: string;
  exitCode: number | null;
  closedByUser: boolean;
}

export interface LspServerSpec {
  languageId: string;
  binary: string;
  args: string[];
  available: boolean;
}

export type LspSessionState = 'starting' | 'ready' | 'stopping' | 'stopped' | 'crashed';

export interface LspSessionInfo {
  sessionId: string;
  workspaceRoot: string;
  languageId: string;
  binary: string;
  pid: number | null;
  state: LspSessionState;
  openDocuments: number;
  lastError: string | null;
}

export interface LspDiagnostic {
  filePath: string;
  line: number;
  character: number;
  severity: string;
  message: string;
}

export interface LspStartRequest {
  workspaceRoot: string;
  languageId: string;
  binary: string;
  args: string[];
  userApproved: boolean;
}

export interface LspDiagnosticsEvent {
  kind: 'diagnostics';
  sessionId: string;
  workspaceRoot: string;
  relativePath: string;
  uri: string;
  version: number | null;
  diagnostics: LspDiagnostic[];
}

export interface LspStatusEvent {
  kind: 'status';
  session: LspSessionInfo;
}

export interface LspLogEvent {
  kind: 'log';
  sessionId: string;
  stream: string;
  message: string;
}

export interface RustAnalyzerStatus {
  available: boolean;
  binaryPath: string | null;
  version: string | null;
  error: string | null;
}

export interface CargoWorkspaceInfo {
  hasCargoToml: boolean;
  isWorkspace: boolean;
  workspaceRoot: string;
  manifestPath: string | null;
  members: string[];
}

export interface LspRange {
  startLine: number;
  startCharacter: number;
  endLine: number;
  endCharacter: number;
}

export interface LspCompletionRichItem {
  label: string;
  kind: number | null;
  detail: string | null;
  documentation: string | null;
  insertText: string | null;
}

export interface LspHoverResult {
  contents: string;
  range: LspRange | null;
}

export interface LspLocation {
  relativePath: string | null;
  uri: string;
  range: LspRange;
  insideWorkspace: boolean;
}

export interface LspTextEditPreview {
  startLine: number;
  startCharacter: number;
  endLine: number;
  endCharacter: number;
  newText: string;
}

export interface LspFileEditPlan {
  relativePath: string;
  edits: LspTextEditPreview[];
  newContent: string;
}

export interface WorkspaceEditPlan {
  workspaceRoot: string;
  files: LspFileEditPlan[];
  blockedReasons: string[];
  planToken: string;
}

export interface WorkspaceEditApplyResult {
  appliedFiles: string[];
}

export interface LspPrepareRenameResult {
  canRename: boolean;
  range: LspRange | null;
  placeholder: string | null;
}

export interface LspCodeActionItem {
  title: string;
  kind: string | null;
  isPreferred: boolean;
  editPlan: WorkspaceEditPlan | null;
}

export interface TypeScriptServerStatus {
  available: boolean;
  nodeAvailable: boolean;
  nodeVersion: string | null;
  binaryPath: string | null;
  version: string | null;
  projectTypescriptVersion: string | null;
  projectTsserverLib: string | null;
  error: string | null;
}

export interface TsWorkspaceInfo {
  hasTsOrJsProject: boolean;
  workspaceRoot: string;
  configPath: string | null;
  configKind: string | null;
  extendsTarget: string | null;
  references: string[];
  packageManagerWorkspace: string | null;
  workspacePackages: string[];
}

export interface SyntaxSymbol {
  name: string;
  kind: string;
  startLine: number;
  startColumn: number;
  endLine: number;
  endColumn: number;
  children: SyntaxSymbol[];
}

export interface JsxUiCandidate {
  tag: string;
  idAttr: string | null;
  line: number;
  endLine: number;
  props: string[];
  children: JsxUiCandidate[];
}

export interface SyntaxParseSnapshot {
  language: 'rust' | 'typeScript' | 'tsx' | 'javaScript';
  incremental: boolean;
  hasErrors: boolean;
  errorCount: number;
  symbols: SyntaxSymbol[];
  uiCandidates: JsxUiCandidate[];
}

export interface AstNodeInfo {
  kind: string;
  isNamed: boolean;
  startLine: number;
  startColumn: number;
  endLine: number;
  endColumn: number;
  parentKind: string | null;
  textPreview: string;
}

interface TauriInternals {
  invoke: <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;
  transformCallback?: (cb: (event: { payload: unknown }) => void, once?: boolean) => number;
}

declare global {
  interface Window {
    __TAURI_INTERNALS__?: TauriInternals;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && typeof window.__TAURI_INTERNALS__?.invoke === 'function';
}

export function formatStudioError(err: unknown): string {
  if (typeof err === 'string') return err;
  if (err && typeof err === 'object') {
    const rec = err as Record<string, unknown>;
    if (typeof rec.message === 'string' && rec.message.trim().length > 0) {
      return typeof rec.code === 'string' ? `[${rec.code}] ${rec.message}` : rec.message;
    }
    try {
      return JSON.stringify(err);
    } catch {
      return String(err);
    }
  }
  return String(err);
}

export async function invokeStudioCommand<T>(
  cmd: string,
  args?: Record<string, unknown>
): Promise<T> {
  const internals = typeof window !== 'undefined' ? window.__TAURI_INTERNALS__ : undefined;
  if (!internals || typeof internals.invoke !== 'function') {
    throw new Error(`Tauri IPC runtime unavailable for command "${cmd}"`);
  }
  return internals.invoke<T>(cmd, args);
}

export async function listenStudioEvent<T>(
  eventName: string,
  handler: (payload: T) => void
): Promise<() => void> {
  if (!isTauriRuntime()) return () => {};
  const internals = window.__TAURI_INTERNALS__!;
  if (typeof internals.transformCallback !== 'function') return () => {};

  const callbackId = internals.transformCallback((ev) => {
    handler(ev.payload as T);
  });

  const eventId = await internals.invoke<number>('plugin:event|listen', {
    event: eventName,
    target: { kind: 'Any' },
    handler: callbackId,
  });

  return () => {
    void internals.invoke('plugin:event|unlisten', {
      event: eventName,
      eventId,
    });
  };
}

export const studioApi = {
  healthCheck: () => invokeStudioCommand<StudioHealthCheck>('studio_health_check'),
  pickFolder: () => invokeStudioCommand<string | null>('studio_pick_folder'),
  probeEnvironment: () => invokeStudioCommand<ToolProbeStatus[]>('sdk_probe_environment'),
  discoverBlazeMotion: () => invokeStudioCommand<BlazeMotionCapabilities>('blaze_motion_discover'),
  listRecentProjects: () => invokeStudioCommand<RecentProjectEntry[]>('project_list_recent'),
  createProject: (request: CreateProjectDiskRequest) =>
    invokeStudioCommand<OpenedProjectSnapshot>('project_create', { request }),
  openProject: (rootPath: string) =>
    invokeStudioCommand<OpenedProjectSnapshot>('project_open', { rootPath }),
  readTree: (rootPath: string, maxDepth = 6) =>
    invokeStudioCommand<FileTreeNode[]>('fs_read_tree', { rootPath, maxDepth }),
  readFile: (rootPath: string, relativePath: string) =>
    invokeStudioCommand<FileContentResponse>('fs_read_file', { rootPath, relativePath }),
  writeFile: (rootPath: string, relativePath: string, content: string) =>
    invokeStudioCommand<number>('fs_write_file', { rootPath, relativePath, content }),
  createEntry: (rootPath: string, relativePath: string, isDir: boolean) =>
    invokeStudioCommand<void>('fs_create_entry', { rootPath, relativePath, isDir }),
  renameEntry: (rootPath: string, oldRelativePath: string, newRelativePath: string) =>
    invokeStudioCommand<void>('fs_rename_entry', {
      rootPath,
      oldRelativePath,
      newRelativePath,
    }),
  deleteEntry: (rootPath: string, relativePath: string) =>
    invokeStudioCommand<void>('fs_delete_entry', { rootPath, relativePath }),
  createCheckpoint: (repoRoot: string, label: string) =>
    invokeStudioCommand<CheckpointInfo>('git_create_checkpoint', { repoRoot, label }),
  listCheckpoints: (repoRoot: string, limit = 50) =>
    invokeStudioCommand<CheckpointInfo[]>('git_list_checkpoints', { repoRoot, limit }),
  gitStatus: (repoRoot: string) => invokeStudioCommand<GitStatusSummary>('git_status', { repoRoot }),
  gitDiff: (repoRoot: string, scope: DiffScope, path?: string, maxLinesPerFile?: number) =>
    invokeStudioCommand<FileDiff[]>('git_diff', {
      repoRoot,
      scope,
      path: path ?? null,
      maxLinesPerFile: maxLinesPerFile ?? null,
    }),
  planRestore: (repoRoot: string, checkpointId: string) =>
    invokeStudioCommand<RestorePlan>('git_plan_restore', { repoRoot, checkpointId }),
  restoreCheckpoint: (repoRoot: string, checkpointId: string, planToken: string, confirm: boolean) =>
    invokeStudioCommand<RestoreResult>('git_restore_checkpoint', {
      repoRoot,
      checkpointId,
      planToken,
      confirm,
    }),
  detectShells: () => invokeStudioCommand<ShellInfo[]>('pty_detect_shells'),
  ptySpawn: (cols: number, rows: number, shell?: string) =>
    invokeStudioCommand<PtySessionInfo>('pty_spawn', { cols, rows, shell: shell ?? null }),
  ptyWrite: (sessionId: string, data: string) =>
    invokeStudioCommand<void>('pty_write', { sessionId, data }),
  ptyResize: (sessionId: string, cols: number, rows: number) =>
    invokeStudioCommand<void>('pty_resize', { sessionId, cols, rows }),
  ptyClose: (sessionId: string) => invokeStudioCommand<void>('pty_close', { sessionId }),
  ptyList: () => invokeStudioCommand<PtySessionInfo[]>('pty_list'),
  lspDiscoverServers: () => invokeStudioCommand<LspServerSpec[]>('lsp_discover_servers'),
  lspStartSession: (request: LspStartRequest) =>
    invokeStudioCommand<LspSessionInfo>('lsp_start_session', { request }),
  lspStopSession: (sessionId: string) =>
    invokeStudioCommand<void>('lsp_stop_session', { sessionId }),
  lspSessionStatus: (sessionId: string) =>
    invokeStudioCommand<LspSessionInfo>('lsp_session_status', { sessionId }),
  lspListSessions: () => invokeStudioCommand<LspSessionInfo[]>('lsp_list_sessions'),
  lspDidOpen: (sessionId: string, relativePath: string, languageId: string, content: string) =>
    invokeStudioCommand<number>('lsp_did_open', { sessionId, relativePath, languageId, content }),
  lspDidChange: (
    sessionId: string,
    relativePath: string,
    content: string,
    expectedVersion?: number
  ) =>
    invokeStudioCommand<number>('lsp_did_change', {
      sessionId,
      relativePath,
      content,
      expectedVersion: expectedVersion ?? null,
    }),
  lspDidSave: (sessionId: string, relativePath: string, content?: string) =>
    invokeStudioCommand<void>('lsp_did_save', {
      sessionId,
      relativePath,
      content: content ?? null,
    }),
  lspDidClose: (sessionId: string, relativePath: string) =>
    invokeStudioCommand<boolean>('lsp_did_close', { sessionId, relativePath }),
  lspSendRequest: <T = unknown>(
    sessionId: string,
    method: string,
    params?: unknown,
    timeoutMs?: number
  ) =>
    invokeStudioCommand<T>('lsp_send_request', {
      sessionId,
      method,
      params: params ?? null,
      timeoutMs: timeoutMs ?? null,
    }),
  lspDiscoverRustAnalyzer: () =>
    invokeStudioCommand<RustAnalyzerStatus>('lsp_discover_rust_analyzer'),
  lspDiscoverCargoWorkspace: (workspaceRoot: string) =>
    invokeStudioCommand<CargoWorkspaceInfo>('lsp_discover_cargo_workspace', { workspaceRoot }),
  lspEnsureRustSession: (workspaceRoot: string, binary: string, userApproved: boolean) =>
    invokeStudioCommand<LspSessionInfo>('lsp_ensure_rust_session', {
      workspaceRoot,
      binary,
      userApproved,
    }),
  lspCompletion: (sessionId: string, relativePath: string, line: number, character: number) =>
    invokeStudioCommand<LspCompletionRichItem[]>('lsp_completion', {
      sessionId,
      relativePath,
      line,
      character,
    }),
  lspHover: (sessionId: string, relativePath: string, line: number, character: number) =>
    invokeStudioCommand<LspHoverResult | null>('lsp_hover', {
      sessionId,
      relativePath,
      line,
      character,
    }),
  lspDefinition: (sessionId: string, relativePath: string, line: number, character: number) =>
    invokeStudioCommand<LspLocation[]>('lsp_definition', {
      sessionId,
      relativePath,
      line,
      character,
    }),
  lspReferences: (
    sessionId: string,
    relativePath: string,
    line: number,
    character: number,
    includeDeclaration = true
  ) =>
    invokeStudioCommand<LspLocation[]>('lsp_references', {
      sessionId,
      relativePath,
      line,
      character,
      includeDeclaration,
    }),
  lspPrepareRename: (sessionId: string, relativePath: string, line: number, character: number) =>
    invokeStudioCommand<LspPrepareRenameResult>('lsp_prepare_rename', {
      sessionId,
      relativePath,
      line,
      character,
    }),
  lspRenamePlan: (
    sessionId: string,
    relativePath: string,
    line: number,
    character: number,
    newName: string
  ) =>
    invokeStudioCommand<WorkspaceEditPlan>('lsp_rename_plan', {
      sessionId,
      relativePath,
      line,
      character,
      newName,
    }),
  lspCodeActions: (
    sessionId: string,
    relativePath: string,
    startLine: number,
    startCharacter: number,
    endLine: number,
    endCharacter: number
  ) =>
    invokeStudioCommand<LspCodeActionItem[]>('lsp_code_actions', {
      sessionId,
      relativePath,
      startLine,
      startCharacter,
      endLine,
      endCharacter,
    }),
  lspApplyWorkspaceEdit: (
    workspaceRoot: string,
    plan: WorkspaceEditPlan,
    confirm: boolean
  ) =>
    invokeStudioCommand<WorkspaceEditApplyResult>('lsp_apply_workspace_edit', {
      workspaceRoot,
      plan,
      confirm,
    }),
  lspDiscoverTypeScriptServer: (workspaceRoot?: string) =>
    invokeStudioCommand<TypeScriptServerStatus>('lsp_discover_typescript_server', {
      workspaceRoot: workspaceRoot ?? null,
    }),
  lspDiscoverTsWorkspace: (workspaceRoot: string) =>
    invokeStudioCommand<TsWorkspaceInfo>('lsp_discover_ts_workspace', { workspaceRoot }),
  lspEnsureTypeScriptSession: (workspaceRoot: string, binary: string, userApproved: boolean) =>
    invokeStudioCommand<LspSessionInfo>('lsp_ensure_typescript_session', {
      workspaceRoot,
      binary,
      userApproved,
    }),
  syntaxParse: (
    workspaceRoot: string | undefined,
    relativePath: string,
    content: string
  ) =>
    invokeStudioCommand<SyntaxParseSnapshot | null>('syntax_parse_document', {
      workspaceRoot: workspaceRoot ?? null,
      relativePath,
      content,
    }),
  syntaxEnclosing: (
    workspaceRoot: string | undefined,
    relativePath: string,
    line: number,
    column: number
  ) =>
    invokeStudioCommand<SyntaxSymbol[]>('syntax_enclosing_symbols', {
      workspaceRoot: workspaceRoot ?? null,
      relativePath,
      line,
      column,
    }),
  syntaxNodeAt: (
    workspaceRoot: string | undefined,
    relativePath: string,
    line: number,
    column: number
  ) =>
    invokeStudioCommand<AstNodeInfo | null>('syntax_node_at', {
      workspaceRoot: workspaceRoot ?? null,
      relativePath,
      line,
      column,
    }),
  designerSyncCodeToDocument: (
    relativePath: string,
    source: string,
    currentDocument: unknown
  ) =>
    invokeStudioCommand<{
      updatedDocument: unknown;
      extractedCustomCode: string;
      syncedCount: number;
      lineMappings: Record<string, { nodeId: string; filePath: string; declarationLine: number; handlerLine?: number }>;
    }>('designer_sync_code_to_document', {
      relativePath,
      source,
      currentDocument,
    }),
  designerRenderWebPreview: (document: unknown) =>
    invokeStudioCommand<string>('designer_render_web_preview', { document }),
  blazeaiProbeRuntimes: (ollamaUrl?: string, llamacppUrl?: string) =>
    invokeStudioCommand<LlmRuntimeStatus>('blazeai_probe_runtimes', {
      ollamaUrl: ollamaUrl ?? null,
      llamacppUrl: llamacppUrl ?? null,
    }),
  blazeaiStreamChat: (params: {
    requestId: string;
    backend: 'ollama' | 'llamaCpp';
    endpointUrl?: string;
    model: string;
    personaId: string;
    permissionLevel: number;
    history: Array<{ role: string; content: string }>;
    prompt: string;
    workspaceRoot?: string;
    workspaceContext: {
      projectName: string;
      framework: string;
      activeFilePath?: string;
      activeFileContent?: string;
      openFiles: string[];
      selectedNodeSummary?: string;
      diagnosticsSummary?: string;
    };
  }) => invokeStudioCommand<BlazeChatStreamResult>('blazeai_stream_chat', params),
  blazeaiCancelStream: (requestId: string) =>
    invokeStudioCommand<boolean>('blazeai_cancel_stream', { requestId }),
  blazeaiPlanEdit: (params: {
    workspaceRoot: string;
    relativePath: string;
    proposedContent: string;
    summary: string;
    modelName: string;
    personaId: string;
  }) => invokeStudioCommand<BlazeEditPlanView>('blazeai_plan_edit', params),
  blazeaiApplyEdit: (params: {
    workspaceRoot: string;
    planToken: string;
    permissionLevel: number;
    userApproved: boolean;
    checkpointLabel?: string;
  }) => invokeStudioCommand<BlazeApplyEditResult>('blazeai_apply_edit', params),
  blazeaiDiscardEdit: (planToken: string) =>
    invokeStudioCommand<boolean>('blazeai_discard_edit', { planToken }),
  designerRenderFrameworkPreview: (document: unknown, framework: string) =>
    invokeStudioCommand<string>('designer_render_framework_preview', { document, framework }),
  toolchainProbe: () => invokeStudioCommand<ToolchainEntry[]>('toolchain_probe', {}),
  toolchainRunTask: (
    workspaceRoot: string,
    framework: string,
    task: 'build' | 'test' | 'run',
    taskId: string,
    releaseProfile = false
  ) =>
    invokeStudioCommand<ToolchainTaskResult>('toolchain_run_task', {
      workspaceRoot,
      framework,
      task,
      taskId,
      releaseProfile,
    }),
  pluginsList: (workspaceRoot?: string) =>
    invokeStudioCommand<DiscoveredPlugin[]>('plugins_list', {
      workspaceRoot: workspaceRoot ?? null,
    }),
  pluginsToggle: (pluginId: string, enabled: boolean) =>
    invokeStudioCommand<boolean>('plugins_toggle', { pluginId, enabled }),
  debugStartSession: (workspaceRoot: string, relativeBinary: string, userApproved: boolean) =>
    invokeStudioCommand<DebuggerSessionInfo>('debug_start_session', {
      workspaceRoot,
      relativeBinary,
      userApproved,
    }),
  debugSetBreakpoint: (sessionId: string, file: string, line: number) =>
    invokeStudioCommand<MiCommandResult>('debug_set_breakpoint', { sessionId, file, line }),
  debugRun: (sessionId: string) =>
    invokeStudioCommand<MiCommandResult>('debug_run', { sessionId }),
  debugContinue: (sessionId: string) =>
    invokeStudioCommand<MiCommandResult>('debug_continue', { sessionId }),
  debugStepOver: (sessionId: string) =>
    invokeStudioCommand<MiCommandResult>('debug_step_over', { sessionId }),
  debugStackFrames: (sessionId: string) =>
    invokeStudioCommand<MiCommandResult>('debug_stack_frames', { sessionId }),
  debugEvaluate: (sessionId: string, expr: string) =>
    invokeStudioCommand<MiCommandResult>('debug_evaluate', { sessionId, expr }),
  debugStopSession: (sessionId: string) =>
    invokeStudioCommand<void>('debug_stop_session', { sessionId }),
  pickFile: () => invokeStudioCommand<PickedExternalFile | null>('studio_pick_file', {}),
  saveFileAs: (defaultName: string, content: string) =>
    invokeStudioCommand<SavedFileAsResult | null>('studio_save_file_as', { defaultName, content }),
  quitApp: () => invokeStudioCommand<void>('studio_quit_app', {}),
  launchWebPreview: (workspaceRoot: string, relativeEntry: string, openExternalBrowser: boolean) =>
    invokeStudioCommand<WebPreviewLaunchResult>('studio_launch_web_preview', {
      workspaceRoot,
      relativeEntry,
      openExternalBrowser,
    }),
  studioSyncPreviewBuffers: (workspaceRoot: string, files: Record<string, string>) =>
    invokeStudioCommand<void>('studio_sync_preview_buffers', {
      workspaceRoot,
      files,
    }),
  studioPickAndImportAsset: (
    workspaceRoot: string,
    activeFileRelPath: string,
    assetKind: 'image' | 'media' | 'any'
  ) =>
    invokeStudioCommand<PickedAssetResult | null>('studio_pick_and_import_asset', {
      workspaceRoot,
      activeFileRelPath,
      assetKind,
    }),
  searchInFiles: (rootPath: string, query: string, caseSensitive: boolean, maxResults = 300) =>
    invokeStudioCommand<WorkspaceSearchMatch[]>('fs_search_in_files', {
      rootPath,
      query,
      caseSensitive,
      maxResults,
    }),
  replaceInFiles: (
    rootPath: string,
    query: string,
    replacement: string,
    caseSensitive: boolean
  ) =>
    invokeStudioCommand<WorkspaceReplaceResult>('fs_replace_in_files', {
      rootPath,
      query,
      replacement,
      caseSensitive,
    }),
  pluginsCatalogList: (workspaceRoot?: string) =>
    invokeStudioCommand<CatalogPluginPack[]>('plugins_catalog_list', {
      workspaceRoot: workspaceRoot ?? null,
    }),
  pluginsInstallCatalog: (pluginId: string) =>
    invokeStudioCommand<DiscoveredPlugin>('plugins_install_catalog', { pluginId }),
  pluginsUninstallGlobal: (pluginId: string) =>
    invokeStudioCommand<boolean>('plugins_uninstall_global', { pluginId }),
};
