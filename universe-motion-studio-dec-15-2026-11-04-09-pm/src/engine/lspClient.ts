import {
  LspCodeActionItem,
  LspCompletionRichItem,
  LspDiagnostic,
  LspDiagnosticsEvent,
  LspHoverResult,
  LspLocation,
  LspSessionInfo,
  LspStatusEvent,
  WorkspaceEditApplyResult,
  WorkspaceEditPlan,
  isTauriRuntime,
  listenStudioEvent,
  studioApi,
} from './tauriBridge';

export interface LspWorkspaceSnapshot {
  sessions: LspSessionInfo[];
  diagnosticsByPath: Record<string, LspDiagnostic[]>;
}

export function resolveLspLanguageId(filePath: string, fallback = 'plaintext'): string {
  const lower = filePath.toLowerCase();
  if (lower.endsWith('.rs')) return 'rust';
  if (lower.endsWith('.tsx')) return 'typescriptreact';
  if (lower.endsWith('.ts')) return 'typescript';
  if (lower.endsWith('.jsx')) return 'javascriptreact';
  if (lower.endsWith('.js')) return 'javascript';
  return fallback;
}

export function sessionFamilyForFile(filePath: string): 'rust' | 'typescript' | null {
  const lower = filePath.toLowerCase();
  if (lower.endsWith('.rs')) return 'rust';
  if (
    lower.endsWith('.ts') ||
    lower.endsWith('.tsx') ||
    lower.endsWith('.js') ||
    lower.endsWith('.jsx')
  ) {
    return 'typescript';
  }
  return null;
}

/**
 * Thin frontend state bridge for LSP sessions & diagnostics.
 * Never spawns executables directly; only forwards editor document lifecycle
 * events to already-approved backend LSP sessions via Tauri IPC.
 */
class LspClientBridge {
  private sessionsById = new Map<string, LspSessionInfo>();
  private diagnosticsByKey = new Map<string, LspDiagnostic[]>();
  private openVersions = new Map<string, number>();
  private docQueues = new Map<string, Promise<void>>();
  private listeners = new Set<() => void>();
  private initialized = false;
  private unlistenFns: Array<() => void> = [];

  private enqueueDocOp(key: string, op: () => Promise<void>): Promise<void> {
    const prev = this.docQueues.get(key) ?? Promise.resolve();
    const next = prev.then(op, op);
    this.docQueues.set(key, next);
    return next;
  }

  async ensureListening(): Promise<void> {
    if (this.initialized || !isTauriRuntime()) return;
    this.initialized = true;

    try {
      const existing = await studioApi.lspListSessions();
      for (const s of existing) {
        this.sessionsById.set(s.sessionId, s);
      }
      this.notify();
    } catch {
      // backend may not be ready yet; live events will populate
    }

    const unDiag = await listenStudioEvent<LspDiagnosticsEvent>('lsp://diagnostics', (ev) => {
      const sess = this.sessionsById.get(ev.sessionId);
      if (sess && (sess.state === 'stopped' || sess.state === 'crashed')) {
        return;
      }
      const key = `${ev.workspaceRoot}::${ev.relativePath}`;
      this.diagnosticsByKey.set(key, ev.diagnostics);
      this.notify();
    });

    const unStatus = await listenStudioEvent<LspStatusEvent>('lsp://status', (ev) => {
      const s = ev.session;
      this.sessionsById.set(s.sessionId, s);
      if (s.state === 'stopped' || s.state === 'crashed') {
        // Clear stale diagnostics for that workspace/session on exit/crash
        for (const key of Array.from(this.diagnosticsByKey.keys())) {
          if (key.startsWith(`${s.workspaceRoot}::`)) {
            this.diagnosticsByKey.delete(key);
          }
        }
        for (const key of Array.from(this.openVersions.keys())) {
          if (key.startsWith(`${s.sessionId}::`)) {
            this.openVersions.delete(key);
          }
        }
      }
      this.notify();
    });

    this.unlistenFns.push(unDiag, unStatus);
  }

  subscribe(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => {
      this.listeners.delete(fn);
    };
  }

  private notify(): void {
    for (const fn of this.listeners) {
      fn();
    }
  }

  getWorkspaceSnapshot(workspaceRoot?: string): LspWorkspaceSnapshot {
    if (!workspaceRoot) {
      return { sessions: [], diagnosticsByPath: {} };
    }
    const sessions = Array.from(this.sessionsById.values()).filter(
      (s) => s.workspaceRoot === workspaceRoot
    );
    const diagnosticsByPath: Record<string, LspDiagnostic[]> = {};
    const prefix = `${workspaceRoot}::`;
    for (const [key, list] of this.diagnosticsByKey.entries()) {
      if (key.startsWith(prefix)) {
        diagnosticsByPath[key.slice(prefix.length)] = list;
      }
    }
    return { sessions, diagnosticsByPath };
  }

  private readySessionsForFile(workspaceRoot?: string, relativePath?: string): LspSessionInfo[] {
    if (!workspaceRoot || !isTauriRuntime()) return [];
    const family = relativePath ? sessionFamilyForFile(relativePath) : null;
    return Array.from(this.sessionsById.values()).filter(
      (s) =>
        s.workspaceRoot === workspaceRoot &&
        s.state === 'ready' &&
        (!family || s.languageId === family)
    );
  }

  async syncOpen(
    workspaceRoot: string | undefined,
    relativePath: string,
    languageId: string,
    content: string
  ): Promise<void> {
    const lspLang = resolveLspLanguageId(relativePath, languageId);
    await Promise.all(
      this.readySessionsForFile(workspaceRoot, relativePath).map((sess) => {
        const key = `${sess.sessionId}::${relativePath}`;
        return this.enqueueDocOp(key, async () => {
          if (this.openVersions.has(key)) return;
          try {
            const ver = await studioApi.lspDidOpen(
              sess.sessionId,
              relativePath,
              lspLang,
              content
            );
            this.openVersions.set(key, ver);
          } catch {
            // non-fatal: editor continues working even if LSP rejects/crashes
          }
        });
      })
    );
  }

  async syncChange(
    workspaceRoot: string | undefined,
    relativePath: string,
    languageId: string,
    content: string
  ): Promise<void> {
    const lspLang = resolveLspLanguageId(relativePath, languageId);
    await Promise.all(
      this.readySessionsForFile(workspaceRoot, relativePath).map((sess) => {
        const key = `${sess.sessionId}::${relativePath}`;
        return this.enqueueDocOp(key, async () => {
          try {
            if (!this.openVersions.has(key)) {
              const ver = await studioApi.lspDidOpen(
                sess.sessionId,
                relativePath,
                lspLang,
                content
              );
              this.openVersions.set(key, ver);
            } else {
              const expected = this.openVersions.get(key);
              const nextVer = await studioApi.lspDidChange(
                sess.sessionId,
                relativePath,
                content,
                expected
              );
              this.openVersions.set(key, nextVer);
            }
          } catch {
            // non-fatal
          }
        });
      })
    );
  }

  async syncSave(
    workspaceRoot: string | undefined,
    relativePath: string,
    content?: string
  ): Promise<void> {
    await Promise.all(
      this.readySessionsForFile(workspaceRoot, relativePath).map((sess) => {
        const key = `${sess.sessionId}::${relativePath}`;
        return this.enqueueDocOp(key, async () => {
          if (!this.openVersions.has(key)) return;
          try {
            await studioApi.lspDidSave(sess.sessionId, relativePath, content);
          } catch {
            // non-fatal
          }
        });
      })
    );
  }

  async syncClose(workspaceRoot: string | undefined, relativePath: string): Promise<void> {
    await Promise.all(
      this.readySessionsForFile(workspaceRoot, relativePath).map((sess) => {
        const key = `${sess.sessionId}::${relativePath}`;
        return this.enqueueDocOp(key, async () => {
          if (!this.openVersions.delete(key)) return;
          try {
            await studioApi.lspDidClose(sess.sessionId, relativePath);
          } catch {
            // non-fatal
          }
        });
      })
    );
  }

  async refreshSessions(): Promise<void> {
    if (!isTauriRuntime()) return;
    try {
      const list = await studioApi.lspListSessions();
      this.sessionsById.clear();
      for (const s of list) {
        this.sessionsById.set(s.sessionId, s);
      }
      this.notify();
    } catch {
      // ignore
    }
  }

  getReadySession(workspaceRoot?: string, languageId?: string): LspSessionInfo | null {
    if (!workspaceRoot || !isTauriRuntime()) return null;
    for (const s of this.sessionsById.values()) {
      if (
        s.workspaceRoot === workspaceRoot &&
        s.state === 'ready' &&
        (!languageId || s.languageId === languageId)
      ) {
        return s;
      }
    }
    return null;
  }

  getTrackedVersion(sessionId: string, relativePath: string): number | undefined {
    return this.openVersions.get(`${sessionId}::${relativePath}`);
  }

  async requestCompletion(
    workspaceRoot: string,
    relativePath: string,
    line0: number,
    char0: number,
    languageId = 'rust'
  ): Promise<LspCompletionRichItem[]> {
    const sess = this.getReadySession(workspaceRoot, languageId);
    if (!sess) return [];
    const verBefore = this.getTrackedVersion(sess.sessionId, relativePath);
    try {
      const items = await studioApi.lspCompletion(sess.sessionId, relativePath, line0, char0);
      const verAfter = this.getTrackedVersion(sess.sessionId, relativePath);
      if (verBefore !== undefined && verAfter !== verBefore) return [];
      return items;
    } catch {
      return [];
    }
  }

  async requestHover(
    workspaceRoot: string,
    relativePath: string,
    line0: number,
    char0: number,
    languageId = 'rust'
  ): Promise<LspHoverResult | null> {
    const sess = this.getReadySession(workspaceRoot, languageId);
    if (!sess) return null;
    const verBefore = this.getTrackedVersion(sess.sessionId, relativePath);
    try {
      const res = await studioApi.lspHover(sess.sessionId, relativePath, line0, char0);
      const verAfter = this.getTrackedVersion(sess.sessionId, relativePath);
      if (verBefore !== undefined && verAfter !== verBefore) return null;
      return res;
    } catch {
      return null;
    }
  }

  async requestDefinition(
    workspaceRoot: string,
    relativePath: string,
    line0: number,
    char0: number,
    languageId = 'rust'
  ): Promise<LspLocation[]> {
    const sess = this.getReadySession(workspaceRoot, languageId);
    if (!sess) return [];
    const verBefore = this.getTrackedVersion(sess.sessionId, relativePath);
    try {
      const locs = await studioApi.lspDefinition(sess.sessionId, relativePath, line0, char0);
      const verAfter = this.getTrackedVersion(sess.sessionId, relativePath);
      if (verBefore !== undefined && verAfter !== verBefore) return [];
      return locs;
    } catch {
      return [];
    }
  }

  async requestReferences(
    workspaceRoot: string,
    relativePath: string,
    line0: number,
    char0: number,
    languageId = 'rust'
  ): Promise<LspLocation[]> {
    const sess = this.getReadySession(workspaceRoot, languageId);
    if (!sess) return [];
    try {
      return await studioApi.lspReferences(sess.sessionId, relativePath, line0, char0, true);
    } catch {
      return [];
    }
  }

  async requestRenamePlan(
    workspaceRoot: string,
    relativePath: string,
    line0: number,
    char0: number,
    newName: string,
    languageId = 'rust'
  ): Promise<WorkspaceEditPlan> {
    const sess = this.getReadySession(workspaceRoot, languageId);
    if (!sess) {
      throw new Error('Aktif rust-analyzer oturumu hazır değil');
    }
    const prep = await studioApi.lspPrepareRename(sess.sessionId, relativePath, line0, char0);
    if (!prep.canRename) {
      throw new Error('Bu konumdaki sembol yeniden adlandırılamaz');
    }
    return studioApi.lspRenamePlan(sess.sessionId, relativePath, line0, char0, newName);
  }

  async requestCodeActions(
    workspaceRoot: string,
    relativePath: string,
    startLine0: number,
    startChar0: number,
    endLine0: number,
    endChar0: number,
    languageId = 'rust'
  ): Promise<LspCodeActionItem[]> {
    const sess = this.getReadySession(workspaceRoot, languageId);
    if (!sess) return [];
    try {
      return await studioApi.lspCodeActions(
        sess.sessionId,
        relativePath,
        startLine0,
        startChar0,
        endLine0,
        endChar0
      );
    } catch {
      return [];
    }
  }

  async applyWorkspaceEdit(
    workspaceRoot: string,
    plan: WorkspaceEditPlan,
    confirm: boolean
  ): Promise<WorkspaceEditApplyResult> {
    return studioApi.lspApplyWorkspaceEdit(workspaceRoot, plan, confirm);
  }
}

export const lspClient = new LspClientBridge();
