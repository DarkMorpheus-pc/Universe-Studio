import React, { useEffect, useState } from 'react';
import { AlertTriangle, Code2, Play, Search, Sparkles, Type, X } from 'lucide-react';
import {
  CargoWorkspaceInfo,
  LspCodeActionItem,
  LspLocation,
  LspSessionInfo,
  RustAnalyzerStatus,
  TsWorkspaceInfo,
  TypeScriptServerStatus,
  WorkspaceEditPlan,
  isTauriRuntime,
  studioApi,
} from '../engine/tauriBridge';
import { lspClient, sessionFamilyForFile } from '../engine/lspClient';

interface RustLspToolsProps {
  workspaceRoot?: string;
  activeFilePath?: string;
  cursorLine: number;
  cursorColumn: number;
  primarySession: LspSessionInfo | null;
  onNavigateToLocation: (relativePath: string, line: number, column: number) => void;
  onAppliedEdit: (appliedFiles: string[]) => void;
  onLog?: (level: 'info' | 'success' | 'warn' | 'error', message: string) => void;
}

export const RustLspTools: React.FC<RustLspToolsProps> = ({
  workspaceRoot,
  activeFilePath,
  cursorLine,
  cursorColumn,
  primarySession,
  onNavigateToLocation,
  onAppliedEdit,
  onLog,
}) => {
  const [raStatus, setRaStatus] = useState<RustAnalyzerStatus | null>(null);
  const [cargoInfo, setCargoInfo] = useState<CargoWorkspaceInfo | null>(null);
  const [tsStatus, setTsStatus] = useState<TypeScriptServerStatus | null>(null);
  const [tsInfo, setTsInfo] = useState<TsWorkspaceInfo | null>(null);
  const [starting, setStarting] = useState(false);
  const [refsList, setRefsList] = useState<LspLocation[] | null>(null);
  const [codeActions, setCodeActions] = useState<LspCodeActionItem[] | null>(null);
  const [renameOpen, setRenameOpen] = useState(false);
  const [renameTarget, setRenameTarget] = useState('');
  const [editPlan, setEditPlan] = useState<WorkspaceEditPlan | null>(null);
  const [editError, setEditError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const fileFamily = activeFilePath ? sessionFamilyForFile(activeFilePath) : null;

  useEffect(() => {
    if (!workspaceRoot || !isTauriRuntime()) {
      setRaStatus(null);
      setCargoInfo(null);
      setTsStatus(null);
      setTsInfo(null);
      return;
    }
    let cancelled = false;
    void Promise.all([
      studioApi.lspDiscoverRustAnalyzer().catch(() => null),
      studioApi.lspDiscoverCargoWorkspace(workspaceRoot).catch(() => null),
      studioApi.lspDiscoverTypeScriptServer(workspaceRoot).catch(() => null),
      studioApi.lspDiscoverTsWorkspace(workspaceRoot).catch(() => null),
    ]).then(([ra, cargo, ts, tsw]) => {
      if (cancelled) return;
      if (ra) setRaStatus(ra);
      if (cargo) setCargoInfo(cargo);
      if (ts) setTsStatus(ts);
      if (tsw) setTsInfo(tsw);
    });
    return () => {
      cancelled = true;
    };
  }, [workspaceRoot]);

  if (!workspaceRoot || !isTauriRuntime()) return null;

  const activeFamily: 'rust' | 'typescript' | null =
    fileFamily ??
    (primarySession?.languageId === 'rust' || primarySession?.languageId === 'typescript'
      ? primarySession.languageId
      : cargoInfo?.hasCargoToml
        ? 'rust'
        : tsInfo?.hasTsOrJsProject
          ? 'typescript'
          : null);

  if (!activeFamily) {
    return null;
  }

  const effectiveRoot = workspaceRoot;
  const readyLsp =
    primarySession && primarySession.languageId === activeFamily && primarySession.state === 'ready';

  const handleStartRustAnalyzer = async () => {
    if (!raStatus?.binaryPath || starting) return;
    setStarting(true);
    setEditError(null);
    try {
      const sess = await studioApi.lspEnsureRustSession(
        workspaceRoot,
        raStatus.binaryPath,
        true // explicit user click approval
      );
      await lspClient.refreshSessions();
      onLog?.('success', `rust-analyzer başlatıldı (PID ${sess.pid ?? '?'})`);
    } catch (err) {
      const msg = String(err);
      setEditError(msg);
      onLog?.('error', `rust-analyzer başlatılamadı: ${msg}`);
    } finally {
      setStarting(false);
    }
  };

  const handleStartTsServer = async () => {
    if (!tsStatus?.binaryPath || starting) return;
    setStarting(true);
    setEditError(null);
    try {
      const sess = await studioApi.lspEnsureTypeScriptSession(
        workspaceRoot,
        tsStatus.binaryPath,
        true
      );
      await lspClient.refreshSessions();
      onLog?.('success', `typescript-language-server başlatıldı (PID ${sess.pid ?? '?'})`);
    } catch (err) {
      const msg = String(err);
      setEditError(msg);
      onLog?.('error', `typescript-language-server başlatılamadı: ${msg}`);
    } finally {
      setStarting(false);
    }
  };

  const handleDefinition = async () => {
    if (!activeFilePath) return;
    setEditError(null);
    const locs = await lspClient.requestDefinition(
      effectiveRoot,
      activeFilePath,
      cursorLine - 1,
      cursorColumn - 1,
      activeFamily
    );
    const inside = locs.find((l) => l.insideWorkspace && l.relativePath);
    if (inside && inside.relativePath) {
      onNavigateToLocation(
        inside.relativePath,
        inside.range.startLine + 1,
        inside.range.startCharacter + 1
      );
    } else if (locs.length > 0) {
      onLog?.('info', `Tanım proje dışında: ${locs[0].uri}`);
    } else {
      onLog?.('info', 'Bu konum için tanım bulunamadı');
    }
  };

  const handleReferences = async () => {
    if (!activeFilePath) return;
    setEditError(null);
    const locs = await lspClient.requestReferences(
      effectiveRoot,
      activeFilePath,
      cursorLine - 1,
      cursorColumn - 1,
      activeFamily
    );
    setRefsList(locs);
  };

  const handleBuildRenamePlan = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!activeFilePath || !renameTarget.trim() || busy) return;
    setBusy(true);
    setEditError(null);
    try {
      const plan = await lspClient.requestRenamePlan(
        effectiveRoot,
        activeFilePath,
        cursorLine - 1,
        cursorColumn - 1,
        renameTarget.trim(),
        activeFamily
      );
      setEditPlan(plan);
      setRenameOpen(false);
    } catch (err) {
      setEditError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleCodeActions = async () => {
    if (!activeFilePath || busy) return;
    setBusy(true);
    setEditError(null);
    try {
      const list = await lspClient.requestCodeActions(
        effectiveRoot,
        activeFilePath,
        cursorLine - 1,
        cursorColumn - 1,
        cursorLine - 1,
        cursorColumn - 1,
        activeFamily
      );
      setCodeActions(list);
    } catch (err) {
      setEditError(String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleConfirmApplyPlan = async () => {
    if (!editPlan || busy || editPlan.blockedReasons.length > 0) return;
    setBusy(true);
    setEditError(null);
    try {
      const res = await lspClient.applyWorkspaceEdit(effectiveRoot, editPlan, true);
      setEditPlan(null);
      onAppliedEdit(res.appliedFiles);
      onLog?.('success', `WorkspaceEdit uygulandı (${res.appliedFiles.length} dosya)`);
    } catch (err) {
      setEditError(String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="shrink-0 border-b border-[#2B2D30] bg-[#1C1D20] text-[11px]">
      <div className="px-3 py-1 flex items-center justify-between gap-2 flex-wrap">
        {!readyLsp ? (
          activeFamily === 'rust' ? (
            <div className="flex items-center gap-2 text-[#A7ACB5]">
              <Code2 className="w-3.5 h-3.5 text-[#C4A46D]" />
              {raStatus && !raStatus.available ? (
                <span data-testid="lsp-ra-missing">
                  rust-analyzer bulunamadı; editör normal modda çalışıyor.
                </span>
              ) : (
                <>
                  <span data-testid="lsp-ra-ready-to-start">
                    {raStatus?.version ?? 'rust-analyzer'}
                    {cargoInfo?.isWorkspace ? ` · Cargo Workspace (${cargoInfo.members.length} üye)` : ''}
                  </span>
                  {raStatus?.available && (
                    <button
                      type="button"
                      data-testid="lsp-start-rust-analyzer"
                      disabled={starting}
                      onClick={() => void handleStartRustAnalyzer()}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-xs bg-[#2B5B84] hover:bg-[#356D9E] text-white font-medium disabled:opacity-40 cursor-pointer"
                    >
                      <Play className="w-3 h-3" />
                      {starting ? 'Başlatılıyor…' : 'rust-analyzer Başlat (Onayla)'}
                    </button>
                  )}
                </>
              )}
            </div>
          ) : (
            <div className="flex items-center gap-2 text-[#A7ACB5]">
              <Code2 className="w-3.5 h-3.5 text-[#7CA7D9]" />
              {tsStatus && !tsStatus.available ? (
                <span data-testid="lsp-ts-missing">
                  {tsStatus.error ?? 'typescript-language-server bulunamadı; editör normal modda çalışıyor.'}
                </span>
              ) : (
                <>
                  <span data-testid="lsp-ts-ready-to-start">
                    TS LSP {tsStatus?.version ?? ''}
                    {tsStatus?.projectTypescriptVersion
                      ? ` · Proje TS v${tsStatus.projectTypescriptVersion}`
                      : ''}
                    {tsInfo?.packageManagerWorkspace
                      ? ` · ${tsInfo.packageManagerWorkspace} workspace`
                      : ''}
                  </span>
                  {tsStatus?.available && (
                    <button
                      type="button"
                      data-testid="lsp-start-ts-server"
                      disabled={starting}
                      onClick={() => void handleStartTsServer()}
                      className="inline-flex items-center gap-1 px-2 py-0.5 rounded-xs bg-[#2B5B84] hover:bg-[#356D9E] text-white font-medium disabled:opacity-40 cursor-pointer"
                    >
                      <Play className="w-3 h-3" />
                      {starting ? 'Başlatılıyor…' : 'TypeScript LSP Başlat (Onayla)'}
                    </button>
                  )}
                </>
              )}
            </div>
          )
        ) : (
          <div className="flex items-center gap-1.5 flex-wrap">
            <span className="text-[#73A37E] font-medium mr-1">
              {activeFamily === 'rust' ? 'Rust LSP' : 'TS/JS LSP'}
            </span>
            <button
              type="button"
              data-testid="lsp-btn-definition"
              onClick={() => void handleDefinition()}
              className="px-2 py-0.5 rounded-xs bg-[#25272B] hover:bg-[#2F3238] text-[#D4D6DC] border border-[#32343A] cursor-pointer"
            >
              Tanıma Git
            </button>
            <button
              type="button"
              data-testid="lsp-btn-references"
              onClick={() => void handleReferences()}
              className="inline-flex items-center gap-1 px-2 py-0.5 rounded-xs bg-[#25272B] hover:bg-[#2F3238] text-[#D4D6DC] border border-[#32343A] cursor-pointer"
            >
              <Search className="w-3 h-3" /> Referanslar
            </button>
            <button
              type="button"
              data-testid="lsp-btn-rename"
              onClick={() => {
                setEditError(null);
                setRenameOpen(true);
              }}
              className="inline-flex items-center gap-1 px-2 py-0.5 rounded-xs bg-[#25272B] hover:bg-[#2F3238] text-[#D4D6DC] border border-[#32343A] cursor-pointer"
            >
              <Type className="w-3 h-3" /> Yeniden Adlandır
            </button>
            <button
              type="button"
              data-testid="lsp-btn-code-actions"
              onClick={() => void handleCodeActions()}
              className="inline-flex items-center gap-1 px-2 py-0.5 rounded-xs bg-[#25272B] hover:bg-[#2F3238] text-[#D4D6DC] border border-[#32343A] cursor-pointer"
            >
              <Sparkles className="w-3 h-3" /> Kod İşlemleri
            </button>
          </div>
        )}
      </div>

      {editError && !editPlan && (
        <div
          data-testid="lsp-error-banner"
          role="alert"
          className="px-3 py-1 bg-[#302022] border-t border-[#5C3539] text-[#E0A8AC] flex items-center justify-between"
        >
          <span>{editError}</span>
          <button type="button" onClick={() => setEditError(null)} className="cursor-pointer">
            <X className="w-3 h-3" />
          </button>
        </div>
      )}

      {refsList !== null && (
        <div
          data-testid="lsp-references-panel"
          className="px-3 py-1.5 bg-[#16171A] border-t border-[#2B2D30] max-h-28 overflow-y-auto space-y-1"
        >
          <div className="flex items-center justify-between text-[#9AA0AA]">
            <span>Referanslar ({refsList.length})</span>
            <button type="button" onClick={() => setRefsList(null)} className="cursor-pointer">
              <X className="w-3 h-3" />
            </button>
          </div>
          {refsList.length === 0 ? (
            <div className="text-[#7E828C]">Referans bulunamadı.</div>
          ) : (
            refsList.map((loc, idx) => (
              <button
                key={`${loc.uri}-${loc.range.startLine}-${idx}`}
                type="button"
                data-testid="lsp-reference-item"
                disabled={!loc.insideWorkspace || !loc.relativePath}
                onClick={() =>
                  loc.relativePath &&
                  onNavigateToLocation(
                    loc.relativePath,
                    loc.range.startLine + 1,
                    loc.range.startCharacter + 1
                  )
                }
                className="block w-full text-left font-mono text-[11px] text-[#B8C4D4] hover:text-white disabled:opacity-50 cursor-pointer"
              >
                {loc.relativePath ?? loc.uri}:{loc.range.startLine + 1}:{loc.range.startCharacter + 1}
              </button>
            ))
          )}
        </div>
      )}

      {codeActions !== null && (
        <div
          data-testid="lsp-code-actions-panel"
          className="px-3 py-1.5 bg-[#16171A] border-t border-[#2B2D30] max-h-28 overflow-y-auto space-y-1"
        >
          <div className="flex items-center justify-between text-[#9AA0AA]">
            <span>Kod İşlemleri ({codeActions.length})</span>
            <button type="button" onClick={() => setCodeActions(null)} className="cursor-pointer">
              <X className="w-3 h-3" />
            </button>
          </div>
          {codeActions.length === 0 ? (
            <div className="text-[#7E828C]">Bu konum için kod işlemi yok.</div>
          ) : (
            codeActions.map((act, idx) => (
              <button
                key={`${act.title}-${idx}`}
                type="button"
                data-testid="lsp-code-action-item"
                disabled={!act.editPlan}
                onClick={() => {
                  if (act.editPlan) {
                    setEditPlan(act.editPlan);
                    setCodeActions(null);
                  }
                }}
                className="block w-full text-left text-[11px] text-[#D4D6DC] hover:text-white disabled:opacity-50 cursor-pointer"
              >
                {act.title}
                {act.kind ? <span className="text-[#7E828C]"> ({act.kind})</span> : null}
              </button>
            ))
          )}
        </div>
      )}

      {renameOpen && (
        <form
          data-testid="lsp-rename-form"
          onSubmit={(e) => void handleBuildRenamePlan(e)}
          className="px-3 py-1.5 bg-[#16171A] border-t border-[#2B2D30] flex items-center gap-2"
        >
          <input
            type="text"
            data-testid="lsp-rename-input"
            value={renameTarget}
            onChange={(e) => setRenameTarget(e.target.value)}
            placeholder="Yeni sembol adı…"
            className="px-2 py-0.5 bg-[#121316] border border-[#33363D] rounded-xs text-[#E2E4E8] font-mono text-[11px]"
          />
          <button
            type="submit"
            data-testid="lsp-rename-preview-btn"
            disabled={busy || !renameTarget.trim()}
            className="px-2 py-0.5 rounded-xs bg-[#2B5B84] text-white cursor-pointer disabled:opacity-40"
          >
            Önizle
          </button>
          <button
            type="button"
            onClick={() => setRenameOpen(false)}
            className="px-2 py-0.5 rounded-xs bg-[#2D2F34] text-[#CCCCCC] cursor-pointer"
          >
            İptal
          </button>
        </form>
      )}

      {editPlan && (
        <div
          data-testid="lsp-workspace-edit-modal"
          role="dialog"
          aria-modal="true"
          className="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4"
        >
          <div className="w-full max-w-lg max-h-[80vh] bg-[#1E1F22] border border-[#33363D] rounded-md shadow-2xl flex flex-col overflow-hidden">
            <div className="px-4 py-2.5 bg-[#252526] border-b border-[#2F3136] flex items-center justify-between">
              <span className="text-xs font-semibold text-[#E2E4E8]">
                WorkspaceEdit Önizlemesi ({editPlan.files.length} dosya)
              </span>
              <button
                type="button"
                disabled={busy}
                onClick={() => setEditPlan(null)}
                className="text-[#8F939B] hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="flex-1 overflow-y-auto p-3 space-y-2 text-[11.5px]">
              {editPlan.blockedReasons.length > 0 && (
                <div
                  data-testid="lsp-workspace-edit-blocked"
                  role="alert"
                  className="p-2 rounded-xs bg-[#302022] border border-[#5C3539] text-[#E0A8AC] space-y-1"
                >
                  <div className="flex items-center gap-1 font-semibold">
                    <AlertTriangle className="w-3.5 h-3.5" /> Güvenlik nedeniyle engellendi
                  </div>
                  <ul className="list-disc pl-4">
                    {editPlan.blockedReasons.map((r, i) => (
                      <li key={i}>{r}</li>
                    ))}
                  </ul>
                </div>
              )}
              {editPlan.files.map((f) => (
                <div key={f.relativePath} className="p-2 rounded-xs bg-[#18191B] border border-[#282A2E]">
                  <div className="font-mono text-[#98C3A1] font-semibold">{f.relativePath}</div>
                  <ul className="mt-1 font-mono text-[10.5px] text-[#B8BCC4] space-y-0.5">
                    {f.edits.map((ed, i) => (
                      <li key={i}>
                        Sat {ed.startLine + 1}:{ed.startCharacter + 1} → "{ed.newText}"
                      </li>
                    ))}
                  </ul>
                </div>
              ))}
              {editError && (
                <div role="alert" className="p-2 rounded-xs bg-[#302022] border border-[#5C3539] text-[#E0A8AC]">
                  {editError}
                </div>
              )}
            </div>
            <div className="px-4 py-2 bg-[#252526] border-t border-[#2F3136] flex justify-end gap-2">
              <button
                type="button"
                data-testid="lsp-workspace-edit-cancel"
                disabled={busy}
                onClick={() => setEditPlan(null)}
                className="px-3 py-1 rounded-sm bg-[#2D2F34] text-[#CCCCCC] text-xs cursor-pointer"
              >
                Vazgeç
              </button>
              <button
                type="button"
                data-testid="lsp-workspace-edit-confirm"
                disabled={busy || editPlan.blockedReasons.length > 0 || editPlan.files.length === 0}
                onClick={() => void handleConfirmApplyPlan()}
                className="px-3 py-1 rounded-sm bg-[#2B5B84] hover:bg-[#356D9E] text-white text-xs font-medium disabled:opacity-40 cursor-pointer"
              >
                Onayla ve Uygula
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
