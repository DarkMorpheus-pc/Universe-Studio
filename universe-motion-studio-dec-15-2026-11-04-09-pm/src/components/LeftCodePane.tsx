import React, { useEffect, useMemo, useState } from 'react';
import {
  Check,
  ChevronDown,
  ChevronRight,
  Code2,
  FileCode2,
  FileJson,
  FilePlus2,
  FileText,
  Folder,
  FolderOpen,
  FolderPlus,
  GitBranch,
  Layers,
  Puzzle,
  RefreshCw,
  Search,
  Settings,
  Trash2,
  X,
} from 'lucide-react';
import { ExtensionsMarketplacePanel } from './ExtensionsMarketplacePanel';
import { GitCheckpointsPanel } from './GitCheckpointsPanel';
import { RustLspTools } from './RustLspTools';
import { WorkspaceSearchPanel } from './WorkspaceSearchPanel';
import {
  SyntaxParseSnapshot,
  SyntaxSymbol,
  isTauriRuntime,
  studioApi,
} from '../engine/tauriBridge';
import { lspClient, sessionFamilyForFile } from '../engine/lspClient';
import { ActiveFileTreeNode, ActiveProject, GitCheckpoint, VisualNode } from '../types/ide';
import { MonacoCodeEditor } from './MonacoCodeEditor';

interface LeftCodePaneProps {
  project: ActiveProject;
  activeFilePath: string;
  onSelectFile: (path: string) => void;
  highlightedLine: number | null;
  highlightReason: string | null;
  selectedNodeId: string | null;
  onSelectNode: (nodeId: string) => void;
  onJumpToNodeCode: (nodeId: string) => void;
  onCodeChangeAndSync: (filePath: string, newContent: string) => Promise<boolean> | boolean | void;
  onCreateEntry?: (relativePath: string, isDir: boolean) => void;
  onDeleteEntry?: (relativePath: string) => void;
  checkpoints: GitCheckpoint[];
  onDiskRestored?: (result: { applied: number; preRestoreId: string }) => void;
  onDiskReload?: () => void;
  onRefreshFileTree?: () => void;
  onGitLog?: (level: 'info' | 'success' | 'warn' | 'error', message: string) => void;
  onOpenWorkloads: () => void;
  onOpenSettings: () => void;
  explorerWidth: number;
  onResizeExplorer: (nextWidth: number) => void;
  editorFontSize: number;
  monoFontFamily: string;
  autoSave?: boolean;
  wordWrap?: boolean;
  showMinimap?: boolean;
  onPluginsChanged?: () => void;
  onExecutePluginCommand?: (commandId: string, pluginName: string) => void;
  onDraftsChanged?: (drafts: Record<string, string>) => void;
}

export type LeftSidebarTab = 'explorer' | 'search' | 'schema' | 'checkpoints' | 'extensions';

export const LeftCodePane: React.FC<LeftCodePaneProps> = ({
  project,
  activeFilePath,
  onSelectFile,
  highlightedLine,
  highlightReason,
  selectedNodeId,
  onSelectNode,
  onJumpToNodeCode,
  onCodeChangeAndSync,
  onCreateEntry,
  onDeleteEntry,
  checkpoints,
  onDiskRestored,
  onDiskReload,
  onRefreshFileTree,
  onGitLog,
  onOpenWorkloads,
  onOpenSettings,
  explorerWidth,
  onResizeExplorer,
  editorFontSize,
  monoFontFamily,
  autoSave = false,
  wordWrap = false,
  showMinimap = false,
  onPluginsChanged,
  onExecutePluginCommand,
  onDraftsChanged,
}) => {
  const [sidebarTab, setSidebarTab] = useState<LeftSidebarTab>('explorer');
  const [searchReplaceMode, setSearchReplaceMode] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(false);
  const [rootExpanded, setRootExpanded] = useState(true);
  const [expandedDirs, setExpandedDirs] = useState<Record<string, boolean>>({});
  const [openTabs, setOpenTabs] = useState<string[]>(() => project.files.map((f) => f.path));
  const [draftsByPath, setDraftsByPath] = useState<Record<string, string>>({});
  const [cursorPos, setCursorPos] = useState<{ line: number; column: number }>({
    line: 1,
    column: 1,
  });
  const [creatingKind, setCreatingKind] = useState<'file' | 'dir' | null>(null);
  const [newEntryName, setNewEntryName] = useState('');
  const [resizingExplorer, setResizingExplorer] = useState(false);
  const [lspTick, setLspTick] = useState(0);
  const [lspJumpLine, setLspJumpLine] = useState<{ path: string; line: number } | null>(null);
  const [syntaxSnap, setSyntaxSnap] = useState<SyntaxParseSnapshot | null>(null);
  const [outlineOpen, setOutlineOpen] = useState(false);
  const [enclosingChain, setEnclosingChain] = useState<SyntaxSymbol[]>([]);
  void lspTick;

  useEffect(() => {
    void lspClient.ensureListening();
    return lspClient.subscribe(() => setLspTick((t) => t + 1));
  }, []);

  const explorerDragStartRef = React.useRef<{ startX: number; startWidth: number }>({
    startX: 0,
    startWidth: explorerWidth,
  });

  const activeFile = project.files.find((f) => f.path === activeFilePath) || project.files[0];

  const currentDraft = activeFile
    ? draftsByPath[activeFile.path] ?? activeFile.content
    : '';
  const isDirty = Boolean(
    activeFile &&
      draftsByPath[activeFile.path] !== undefined &&
      draftsByPath[activeFile.path] !== activeFile.content
  );

  useEffect(() => {
    setDraftsByPath({});
  }, [project.name, project.diskRootPath]);

  useEffect(() => {
    onDraftsChanged?.(draftsByPath);
  }, [draftsByPath, onDraftsChanged]);

  const workspaceAssetFiles = useMemo(() => {
    const byPath = new Map<string, (typeof project.files)[number]>();
    for (const f of project.files) {
      byPath.set(f.path, f);
    }
    const walkTree = (nodes: ActiveFileTreeNode[] | undefined) => {
      if (!nodes) return;
      for (const node of nodes) {
        if (node.isDir) {
          walkTree(node.children);
        } else if (!byPath.has(node.path)) {
          byPath.set(node.path, {
            path: node.path,
            name: node.name,
            language: 'plaintext',
            content: '',
          });
        }
      }
    };
    walkTree(project.fileTree);
    return Array.from(byPath.values());
  }, [project.files, project.fileTree]);

  // project-relative paths whose Monaco draft differs from what is loaded from disk
  const dirtyPaths = useMemo(
    () =>
      project.files
        .filter((f) => draftsByPath[f.path] !== undefined && draftsByPath[f.path] !== f.content)
        .map((f) => f.path),
    [project.files, draftsByPath]
  );

  useEffect(() => {
    setOpenTabs((prev) => {
      const validPaths = new Set(project.files.map((f) => f.path));
      const kept = prev.filter((p) => validPaths.has(p));
      if (activeFile && !kept.includes(activeFile.path)) {
        return [...kept, activeFile.path];
      }
      return kept.length > 0 ? kept : project.files.slice(0, 4).map((f) => f.path);
    });
  }, [project.files, activeFile]);

  const codeLines = useMemo(() => currentDraft.split('\n'), [currentDraft]);

  const lspSnap = lspClient.getWorkspaceSnapshot(project.diskRootPath);
  const activeDiagnostics = activeFile ? lspSnap.diagnosticsByPath[activeFile.path] ?? [] : [];
  const activeFamily = activeFile ? sessionFamilyForFile(activeFile.path) : null;
  const primaryLsp =
    (activeFamily
      ? lspSnap.sessions.find((s) => s.languageId === activeFamily)
      : undefined) ??
    lspSnap.sessions[0] ??
    null;

  useEffect(() => {
    if (!project.diskRootPath || !activeFile) return;
    void lspClient.syncOpen(
      project.diskRootPath,
      activeFile.path,
      activeFile.language,
      currentDraft
    );
  }, [project.diskRootPath, activeFile?.path, primaryLsp?.sessionId, primaryLsp?.state]);

  // Incremental Tree-sitter parse on active file & buffer edits
  useEffect(() => {
    if (!isTauriRuntime() || !activeFile) {
      setSyntaxSnap(null);
      return;
    }
    const lower = activeFile.path.toLowerCase();
    if (
      !lower.endsWith('.rs') &&
      !lower.endsWith('.ts') &&
      !lower.endsWith('.tsx') &&
      !lower.endsWith('.js') &&
      !lower.endsWith('.jsx')
    ) {
      setSyntaxSnap(null);
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      void studioApi
        .syntaxParse(project.diskRootPath, activeFile.path, currentDraft)
        .then((snap) => {
          if (!cancelled) setSyntaxSnap(snap);
        })
        .catch(() => {
          if (!cancelled) setSyntaxSnap(null);
        });
    }, 80);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [project.diskRootPath, activeFile?.path, currentDraft]);

  useEffect(() => {
    if (!isTauriRuntime() || !activeFile || !syntaxSnap) {
      setEnclosingChain([]);
      return;
    }
    let cancelled = false;
    void studioApi
      .syntaxEnclosing(
        project.diskRootPath,
        activeFile.path,
        cursorPos.line,
        cursorPos.column
      )
      .then((chain) => {
        if (!cancelled) setEnclosingChain(chain);
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [project.diskRootPath, activeFile?.path, syntaxSnap, cursorPos.line, cursorPos.column]);

  const handleSelectAndOpenTab = (path: string) => {
    setOpenTabs((prev) => (prev.includes(path) ? prev : [...prev, path]));
    onSelectFile(path);
  };

  const handleCloseTab = (e: React.MouseEvent, path: string) => {
    e.stopPropagation();
    if (openTabs.length <= 1) return;
    const nextTabs = openTabs.filter((p) => p !== path);
    setOpenTabs(nextTabs);
    void lspClient.syncClose(project.diskRootPath, path);
    if (activeFile?.path === path && nextTabs[0]) {
      onSelectFile(nextTabs[0]);
    }
  };

  const handleApplyCodeSync = async (contentOverride?: string) => {
    if (!activeFile) return;
    const contentToSave = contentOverride ?? currentDraft;
    const ok = await onCodeChangeAndSync(activeFile.path, contentToSave);
    if (ok !== false) {
      void lspClient.syncSave(project.diskRootPath, activeFile.path, contentToSave);
      setDraftsByPath((prev) => {
        const next = { ...prev };
        delete next[activeFile.path];
        return next;
      });
    }
  };

  useEffect(() => {
    if (!autoSave || !activeFile) return;
    const draft = draftsByPath[activeFile.path];
    if (draft === undefined || draft === activeFile.content) return;
    const timer = window.setTimeout(() => {
      handleApplyCodeSync(draft);
    }, 1000);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [autoSave, activeFile?.path, draftsByPath]);

  const cmdRefs = React.useRef({
    activeFile,
    currentDraft,
    draftsByPath,
    openTabs,
    project,
    handleApplyCodeSync,
    onCodeChangeAndSync,
    onDiskReload,
    onGitLog,
    onSelectFile,
  });
  cmdRefs.current = {
    activeFile,
    currentDraft,
    draftsByPath,
    openTabs,
    project,
    handleApplyCodeSync,
    onCodeChangeAndSync,
    onDiskReload,
    onGitLog,
    onSelectFile,
  };

  useEffect(() => {
    const onLeftCmd = (ev: Event) => {
      const detail = (
        ev as CustomEvent<{
          type:
            | 'save-active'
            | 'save-all'
            | 'save-as'
            | 'revert-file'
            | 'close-active-tab'
            | 'new-file'
            | 'open-sidebar'
            | 'toggle-sidebar'
            | 'toggle-outline';
          tab?: LeftSidebarTab;
          replaceMode?: boolean;
          resolve?: () => void;
        }>
      ).detail;
      if (!detail) return;
      const cur = cmdRefs.current;
      switch (detail.type) {
        case 'save-active':
          void Promise.resolve(cur.handleApplyCodeSync()).finally(() => {
            cur.onGitLog?.('success', `${cur.activeFile?.path ?? 'Dosya'} kaydedildi.`);
            detail.resolve?.();
          });
          break;
        case 'save-all': {
          const entries = Object.entries(cur.draftsByPath);
          if (entries.length === 0) {
            void Promise.resolve(cur.handleApplyCodeSync()).finally(() => {
              cur.onGitLog?.('info', 'Tüm açık dosyalar zaten güncel.');
              detail.resolve?.();
            });
            break;
          }
          void (async () => {
            for (const [p, text] of entries) {
              await cur.onCodeChangeAndSync(p, text);
              void lspClient.syncSave(cur.project.diskRootPath, p, text);
            }
            setDraftsByPath({});
            cur.onGitLog?.('success', `${entries.length} dosya diske kaydedildi (Tümünü Kaydet).`);
          })().finally(() => detail.resolve?.());
          break;
        }
        case 'save-as': {
          if (!cur.activeFile) break;
          const fileName = cur.activeFile.name || 'untitled.txt';
          const content = cur.currentDraft;
          if (isTauriRuntime()) {
            void studioApi
              .saveFileAs(fileName, content)
              .then((res) => {
                if (res) {
                  cur.onGitLog?.(
                    'success',
                    `Farklı Kaydet tamamlandı: ${res.savedPath} (${res.bytesWritten} bayt)`
                  );
                }
              })
              .catch((err) => {
                cur.onGitLog?.('error', `Farklı Kaydet hatası: ${String(err)}`);
              });
          } else {
            const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
            const url = URL.createObjectURL(blob);
            const a = document.createElement('a');
            a.href = url;
            a.download = fileName;
            a.click();
            URL.revokeObjectURL(url);
            cur.onGitLog?.('success', `${fileName} indirildi (Farklı Kaydet).`);
          }
          break;
        }
        case 'revert-file': {
          if (!cur.activeFile) break;
          setDraftsByPath((prev) => {
            const next = { ...prev };
            delete next[cur.activeFile!.path];
            return next;
          });
          cur.onDiskReload?.();
          cur.onGitLog?.('warn', `${cur.activeFile.path} diskteki son kayıtlı haline döndürüldü.`);
          break;
        }
        case 'close-active-tab': {
          if (!cur.activeFile || cur.openTabs.length <= 1) break;
          const target = cur.activeFile.path;
          const nextTabs = cur.openTabs.filter((p) => p !== target);
          setOpenTabs(nextTabs);
          void lspClient.syncClose(cur.project.diskRootPath, target);
          if (nextTabs[0]) cur.onSelectFile(nextTabs[0]);
          break;
        }
        case 'new-file':
          setSidebarTab('explorer');
          setSidebarCollapsed(false);
          setCreatingKind('file');
          break;
        case 'open-sidebar':
          if (detail.tab) {
            if (detail.tab === 'search') {
              setSearchReplaceMode(Boolean(detail.replaceMode));
            }
            setSidebarTab(detail.tab);
            setSidebarCollapsed(false);
          }
          break;
        case 'toggle-sidebar':
          setSidebarCollapsed((v) => !v);
          break;
        case 'toggle-outline':
          setOutlineOpen((v) => !v);
          break;
      }
    };
    window.addEventListener('blaze:left-pane-command', onLeftCmd);
    return () => window.removeEventListener('blaze:left-pane-command', onLeftCmd);
  }, []);

  const handleCreateSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = newEntryName.trim();
    if (!trimmed || !creatingKind || !onCreateEntry) return;
    onCreateEntry(trimmed, creatingKind === 'dir');
    setCreatingKind(null);
    setNewEntryName('');
  };

  const getFileIcon = (name: string) => {
    if (name.endsWith('.json')) return <FileJson className="w-3.5 h-3.5 text-[#9DA0A8] shrink-0" />;
    if (name.endsWith('.css')) return <FileText className="w-3.5 h-3.5 text-[#8A99AD] shrink-0" />;
    return <FileCode2 className="w-3.5 h-3.5 text-[#8A99AD] shrink-0" />;
  };

  const renderTreeNodes = (nodes: ActiveFileTreeNode[], depth = 0): React.ReactNode => {
    return nodes.map((node) => {
      if (node.isDir) {
        const isOpen = expandedDirs[node.path] ?? depth === 0;
        return (
          <div key={node.path}>
            <div className="group flex items-center justify-between pr-1 rounded-sm hover:bg-[#232529]">
              <button
                type="button"
                onClick={() =>
                  setExpandedDirs((prev) => ({ ...prev, [node.path]: !isOpen }))
                }
                style={{ paddingLeft: `${8 + depth * 12}px` }}
                className="flex-1 flex items-center gap-1.5 py-1 text-left text-[#C5C8D0] cursor-pointer min-w-0"
              >
                {isOpen ? (
                  <ChevronDown className="w-3 h-3 text-[#8A8E96] shrink-0" />
                ) : (
                  <ChevronRight className="w-3 h-3 text-[#8A8E96] shrink-0" />
                )}
                <Folder className="w-3.5 h-3.5 text-[#8A99AD] shrink-0" />
                <span className="truncate font-mono text-[11px]">{node.name}</span>
              </button>
              {onDeleteEntry && (
                <button
                  type="button"
                  onClick={() => onDeleteEntry(node.path)}
                  title={`${node.name} klasörünü sil`}
                  className="opacity-0 group-hover:opacity-100 p-0.5 text-[#8A8E96] hover:text-[#D89696] cursor-pointer"
                >
                  <Trash2 className="w-3 h-3" />
                </button>
              )}
            </div>
            {isOpen && (node.children?.length ?? 0) > 0 && renderTreeNodes(node.children, depth + 1)}
          </div>
        );
      }

      const active = node.path === activeFile?.path;
      return (
        <div
          key={node.path}
          className={`group flex items-center justify-between pr-1 rounded-sm transition-colors ${
            active
              ? 'bg-[#263547] text-[#E8ECEF]'
              : 'text-[#A6AAB4] hover:bg-[#232529] hover:text-[#DCDFE6]'
          }`}
        >
          <button
            type="button"
            onClick={() => handleSelectAndOpenTab(node.path)}
            style={{ paddingLeft: `${18 + depth * 12}px` }}
            className="flex-1 flex items-center gap-1.5 py-1 text-left cursor-pointer min-w-0"
          >
            {getFileIcon(node.name)}
            <span className="truncate font-mono text-[11px]">{node.name}</span>
          </button>
          {onDeleteEntry && (
            <button
              type="button"
              onClick={() => onDeleteEntry(node.path)}
              title={`${node.name} dosyasını sil`}
              className="opacity-0 group-hover:opacity-100 p-0.5 text-[#8A8E96] hover:text-[#D89696] cursor-pointer"
            >
              <Trash2 className="w-3 h-3" />
            </button>
          )}
        </div>
      );
    });
  };

  const tabFiles = openTabs
    .map((p) => project.files.find((f) => f.path === p))
    .filter((f): f is NonNullable<typeof f> => Boolean(f));

  return (
    <div className="h-full flex min-w-0 bg-[#1E1F22]">
      {/* Far-Left Android Studio / VS Code Monochrome Activity Rail */}
      <aside
        aria-label="Sol araç çubuğu"
        className="w-10 bg-[#1E1F22] border-r border-[#2B2D30] flex flex-col items-center py-2 justify-between shrink-0"
      >
        <div className="flex flex-col items-center gap-1.5">
          <button
            type="button"
            aria-label="Proje Dosya Gezgini"
            title="Proje Dosya Gezgini"
            onClick={() => {
              if (sidebarTab === 'explorer') setSidebarCollapsed(!sidebarCollapsed);
              else {
                setSidebarTab('explorer');
                setSidebarCollapsed(false);
              }
            }}
            className={`w-7 h-7 rounded-sm flex items-center justify-center transition-colors cursor-pointer ${
              !sidebarCollapsed && sidebarTab === 'explorer'
                ? 'bg-[#2C2F36] text-[#E2E4E8]'
                : 'text-[#8C9099] hover:text-[#D4D6DC] hover:bg-[#26282D]'
            }`}
          >
            <Folder className="w-4 h-4" />
          </button>

          <button
            type="button"
            data-testid="rail-search"
            aria-label="Dosyalarda Ara ve Değiştir"
            title="Dosyalarda Ara (Ctrl+Shift+F)"
            onClick={() => {
              if (sidebarTab === 'search') setSidebarCollapsed(!sidebarCollapsed);
              else {
                setSidebarTab('search');
                setSidebarCollapsed(false);
              }
            }}
            className={`w-7 h-7 rounded-sm flex items-center justify-center transition-colors cursor-pointer ${
              !sidebarCollapsed && sidebarTab === 'search'
                ? 'bg-[#2C2F36] text-[#E2E4E8]'
                : 'text-[#8C9099] hover:text-[#D4D6DC] hover:bg-[#26282D]'
            }`}
          >
            <Search className="w-4 h-4" />
          </button>

          <button
            type="button"
            aria-label="Görsel Bileşen Ağacı (Component Tree)"
            title="Görsel Bileşen Ağacı"
            onClick={() => {
              if (sidebarTab === 'schema') setSidebarCollapsed(!sidebarCollapsed);
              else {
                setSidebarTab('schema');
                setSidebarCollapsed(false);
              }
            }}
            className={`w-7 h-7 rounded-sm flex items-center justify-center transition-colors cursor-pointer ${
              !sidebarCollapsed && sidebarTab === 'schema'
                ? 'bg-[#2C2F36] text-[#E2E4E8]'
                : 'text-[#8C9099] hover:text-[#D4D6DC] hover:bg-[#26282D]'
            }`}
          >
            <Layers className="w-4 h-4" />
          </button>

          <button
            type="button"
            aria-label="Git Checkpoint Geçmişi"
            title="Git Checkpoint Geçmişi"
            onClick={() => {
              if (sidebarTab === 'checkpoints') setSidebarCollapsed(!sidebarCollapsed);
              else {
                setSidebarTab('checkpoints');
                setSidebarCollapsed(false);
              }
            }}
            className={`w-7 h-7 rounded-sm flex items-center justify-center transition-colors cursor-pointer ${
              !sidebarCollapsed && sidebarTab === 'checkpoints'
                ? 'bg-[#2C2F36] text-[#E2E4E8]'
                : 'text-[#8C9099] hover:text-[#D4D6DC] hover:bg-[#26282D]'
            }`}
          >
            <GitBranch className="w-4 h-4" />
          </button>

          <button
            type="button"
            data-testid="rail-extensions"
            aria-label="Eklenti Marketi"
            title="Eklentiler (Ctrl+Shift+X)"
            onClick={() => {
              if (sidebarTab === 'extensions') setSidebarCollapsed(!sidebarCollapsed);
              else {
                setSidebarTab('extensions');
                setSidebarCollapsed(false);
              }
            }}
            className={`w-7 h-7 rounded-sm flex items-center justify-center transition-colors cursor-pointer ${
              !sidebarCollapsed && sidebarTab === 'extensions'
                ? 'bg-[#2C2F36] text-[#E2E4E8]'
                : 'text-[#8C9099] hover:text-[#D4D6DC] hover:bg-[#26282D]'
            }`}
          >
            <Puzzle className="w-4 h-4" />
          </button>
        </div>

        <div className="flex flex-col items-center gap-1.5">
          <button
            type="button"
            onClick={onOpenWorkloads}
            aria-label="Diller ve SDK Yöneticisini Aç"
            title="Diller ve SDK Yöneticisi"
            className="w-7 h-7 rounded-sm flex items-center justify-center text-[#8C9099] hover:text-[#D4D6DC] hover:bg-[#26282D] transition-colors cursor-pointer"
          >
            <Code2 className="w-4 h-4" />
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            aria-label="Sol panelden IDE ayarlarını aç"
            title="Ayarlar (Yazı Tipi ve Düzen)"
            className="w-7 h-7 rounded-sm flex items-center justify-center text-[#8C9099] hover:text-[#D4D6DC] hover:bg-[#26282D] transition-colors cursor-pointer"
          >
            <Settings className="w-4 h-4" />
          </button>
        </div>
      </aside>

      {/* Project Tree / Component Tree Drawer with Resizable Border */}
      {!sidebarCollapsed && (
        <>
          <div
            style={{ width: explorerWidth }}
            className="bg-[#1B1C1E] border-r border-[#2B2D30] flex flex-col shrink-0 select-none min-w-0"
          >
            <div className="h-8 px-2.5 border-b border-[#2B2D30] flex items-center justify-between text-[11.5px] font-medium text-[#C5C8D0]">
              <span className="truncate">
                {sidebarTab === 'explorer'
                  ? 'Proje Mimarisi'
                  : sidebarTab === 'search'
                    ? 'Dosyalarda Ara'
                    : sidebarTab === 'schema'
                      ? 'Bileşen Ağacı'
                      : sidebarTab === 'extensions'
                        ? 'Eklenti Marketi'
                        : 'Git Checkpoints'}
              </span>
              {sidebarTab === 'explorer' && onCreateEntry ? (
                <div className="flex items-center gap-0.5 shrink-0">
                  <button
                    type="button"
                    aria-label="Yeni dosya oluştur"
                    title="Yeni Dosya"
                    onClick={() => {
                      setCreatingKind('file');
                      setNewEntryName('');
                    }}
                    className="p-1 rounded-xs text-[#8E929B] hover:text-[#E2E4E8] hover:bg-[#26282D] cursor-pointer"
                  >
                    <FilePlus2 className="w-3.5 h-3.5" />
                  </button>
                  <button
                    type="button"
                    aria-label="Yeni klasör oluştur"
                    title="Yeni Klasör"
                    onClick={() => {
                      setCreatingKind('dir');
                      setNewEntryName('');
                    }}
                    className="p-1 rounded-xs text-[#8E929B] hover:text-[#E2E4E8] hover:bg-[#26282D] cursor-pointer"
                  >
                    <FolderPlus className="w-3.5 h-3.5" />
                  </button>
                </div>
              ) : (
                <span className="text-[11px] font-normal text-[#7E828C] shrink-0">
                  {project.template.language}
                </span>
              )}
            </div>

            {sidebarTab === 'explorer' && (
              <div className="flex-1 overflow-y-auto p-1.5 space-y-0.5 text-xs">
                {creatingKind && (
                  <form onSubmit={handleCreateSubmit} className="p-1.5 mb-1 bg-[#141517] border border-[#3B6EA5] rounded-xs space-y-1">
                    <div className="text-[10.5px] text-[#9DA0A8]">
                      {creatingKind === 'file' ? 'Yeni Dosya Yolu:' : 'Yeni Klasör Yolu:'}
                    </div>
                    <input
                      autoFocus
                      type="text"
                      value={newEntryName}
                      onChange={(e) => setNewEntryName(e.target.value)}
                      placeholder={creatingKind === 'file' ? 'örn: src/utils.ts' : 'örn: src/components'}
                      className="w-full px-1.5 py-0.5 text-[11px] font-mono bg-[#1E1F22] border border-[#303338] rounded-xs text-[#E2E4E8] focus:outline-none"
                    />
                    <div className="flex justify-end gap-1">
                      <button
                        type="button"
                        onClick={() => setCreatingKind(null)}
                        className="px-1.5 py-0.5 text-[10px] text-[#9DA0A8] hover:text-white cursor-pointer"
                      >
                        İptal
                      </button>
                      <button
                        type="submit"
                        className="px-2 py-0.5 text-[10px] bg-[#2B5B84] text-white rounded-xs cursor-pointer"
                      >
                        Oluştur
                      </button>
                    </div>
                  </form>
                )}

                <button
                  type="button"
                  onClick={() => setRootExpanded(!rootExpanded)}
                  className="w-full flex items-center gap-1.5 px-1.5 py-1 rounded-sm text-left font-medium text-[#DCDFE6] hover:bg-[#25262A] cursor-pointer"
                >
                  {rootExpanded ? (
                    <ChevronDown className="w-3.5 h-3.5 text-[#8A8E96] shrink-0" />
                  ) : (
                    <ChevronRight className="w-3.5 h-3.5 text-[#8A8E96] shrink-0" />
                  )}
                  <FolderOpen className="w-3.5 h-3.5 text-[#9DA0A8] shrink-0" />
                  <span className="truncate">{project.name}</span>
                </button>

                {rootExpanded && (
                  <div className="space-y-0.5">
                    {project.fileTree && project.fileTree.length > 0 ? (
                      renderTreeNodes(project.fileTree, 0)
                    ) : (
                      <div className="pl-3.5 space-y-0.5">
                        {project.files.map((file) => {
                          const active = file.path === activeFile?.path;
                          return (
                            <button
                              key={file.path}
                              type="button"
                              onClick={() => handleSelectAndOpenTab(file.path)}
                              className={`w-full flex items-center gap-1.5 px-2 py-1 rounded-sm text-left transition-colors cursor-pointer ${
                                active
                                  ? 'bg-[#263547] text-[#E8ECEF]'
                                  : 'text-[#A6AAB4] hover:bg-[#232529] hover:text-[#DCDFE6]'
                              }`}
                            >
                              {getFileIcon(file.name)}
                              <span className="truncate font-mono text-[11px]">{file.path}</span>
                            </button>
                          );
                        })}
                      </div>
                    )}
                  </div>
                )}

                {/* Quick Component Jump Section inside Explorer */}
                <div className="pt-2.5 mt-2.5 border-t border-[#282A2E]">
                  <div className="px-2 pb-1 text-[11px] font-medium text-[#858992]">
                    Form Bileşenleri ({project.document.nodes.length})
                  </div>
                  <div className="space-y-0.5">
                    {project.document.nodes.map((node: VisualNode) => (
                      <button
                        key={node.id}
                        type="button"
                        onClick={() => {
                          onSelectNode(node.id);
                          onJumpToNodeCode(node.id);
                        }}
                        className={`w-full px-2 py-0.5 rounded-sm text-left flex items-center justify-between gap-1.5 text-[11px] transition-colors cursor-pointer ${
                          selectedNodeId === node.id
                            ? 'bg-[#263547] text-[#E2E4E8]'
                            : 'text-[#9DA0A8] hover:bg-[#232529] hover:text-[#DCDFE6]'
                        }`}
                      >
                        <span className="font-mono truncate">{node.id}</span>
                        <span className="text-[10px] text-[#6E727A] shrink-0">{node.type}</span>
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {sidebarTab === 'schema' && (
              <div className="flex-1 overflow-y-auto p-1.5 space-y-1 text-xs">
                <div className="px-1.5 py-0.5 text-[11px] text-[#858992]">
                  Çift tıklayarak ilgili kod satırına odaklanın:
                </div>
                {project.document.nodes.map((node) => {
                  const mapping = project.lineMappings[node.id];
                  return (
                    <button
                      key={node.id}
                      type="button"
                      onClick={() => onSelectNode(node.id)}
                      onDoubleClick={() => onJumpToNodeCode(node.id)}
                      className={`w-full px-2 py-1.5 rounded-sm text-left border transition-colors cursor-pointer ${
                        selectedNodeId === node.id
                          ? 'bg-[#263547] border-[#3E6288] text-[#E8ECEF]'
                          : 'bg-[#18191B] border-[#282A2E] text-[#A6AAB4] hover:border-[#383B42]'
                      }`}
                    >
                      <div className="flex items-center justify-between">
                        <span className="font-mono font-medium text-[11px]">{node.id}</span>
                        <span className="text-[10px] font-mono text-[#8A99AD]">
                          Satır {mapping?.declarationLine || 1}
                        </span>
                      </div>
                      <div className="text-[11px] text-[#858992] truncate mt-0.5">
                        {node.type} · &ldquo;{node.text}&rdquo;
                      </div>
                    </button>
                  );
                })}
              </div>
            )}

            {sidebarTab === 'search' && (
              <WorkspaceSearchPanel
                project={project}
                initialShowReplace={searchReplaceMode}
                onJumpToMatch={(relPath, line) => {
                  handleSelectAndOpenTab(relPath);
                  setLspJumpLine({ path: relPath, line });
                }}
                onAfterReplace={() => {
                  setDraftsByPath({});
                  onDiskReload?.();
                }}
                onLog={(l, m) => onGitLog?.(l, m)}
              />
            )}

            {sidebarTab === 'extensions' && (
              <ExtensionsMarketplacePanel
                workspaceRoot={project.diskRootPath}
                onLog={(l, m) => onGitLog?.(l, m)}
                onPluginsChanged={onPluginsChanged}
                onExecutePluginCommand={onExecutePluginCommand}
              />
            )}

            {sidebarTab === 'checkpoints' && project.diskRootPath && isTauriRuntime() && (
              <GitCheckpointsPanel
                repoRoot={project.diskRootPath}
                dirtyPaths={dirtyPaths}
                onRestored={(r) => {
                  // the panel only lets a restore through when the user explicitly agreed to drop the
                  // drafts of the files being rewritten; drafts of untouched files are kept
                  const changed = new Set(r.changedPaths);
                  setDraftsByPath((prev) => Object.fromEntries(Object.entries(prev).filter(([p]) => !changed.has(p))));
                  onDiskRestored?.(r);
                }}
                onReload={() => onDiskReload?.()}
                onLog={(l, m) => onGitLog?.(l, m)}
              />
            )}

            {sidebarTab === 'checkpoints' && !(project.diskRootPath && isTauriRuntime()) && (
              <div className="flex-1 overflow-y-auto p-2 space-y-1.5 text-xs">
                <p className="text-[11px] text-[#858992] leading-relaxed">
                  Bu liste yalnızca oturum içi (bellekte) tasarım anlık görüntüleridir ve geri yüklenemez. Onaylı geri yükleme,
                  diske bağlı bir projeyi masaüstü uygulamasında açtığınızda kullanılabilir.
                </p>
                {checkpoints.length === 0 ? (
                  <div className="p-2.5 rounded-sm bg-[#18191B] border border-[#282A2E] text-[11px] text-[#7E828C]">
                    Henüz kayıtlı checkpoint yok.
                  </div>
                ) : (
                  checkpoints.map((cp) => (
                    <div
                      key={cp.id}
                      className="p-2 rounded-sm bg-[#18191B] border border-[#282A2E] space-y-1"
                    >
                      <div className="flex items-center justify-between text-[11px]">
                        <span className="font-mono text-[#8A99AD]">{cp.timestamp}</span>
                        <span className="text-[10px] text-[#7E828C]">salt okunur</span>
                      </div>
                      <div className="text-[11px] text-[#DCDFE6] leading-snug">{cp.label}</div>
                    </div>
                  ))
                )}
              </div>
            )}
          </div>

          {/* Vertical Resize Sash between Project Explorer and Code Editor */}
          <div
            role="separator"
            aria-orientation="vertical"
            aria-label="Proje gezgini genişliğini boyutlandır"
            data-active={resizingExplorer}
            onPointerDown={(e) => {
              e.preventDefault();
              e.currentTarget.setPointerCapture(e.pointerId);
              explorerDragStartRef.current = {
                startX: e.clientX,
                startWidth: explorerWidth,
              };
              setResizingExplorer(true);
            }}
            onPointerMove={(e) => {
              if (!resizingExplorer) return;
              const delta = e.clientX - explorerDragStartRef.current.startX;
              onResizeExplorer(explorerDragStartRef.current.startWidth + delta);
            }}
            onPointerUp={(e) => {
              if (!resizingExplorer) return;
              e.currentTarget.releasePointerCapture(e.pointerId);
              setResizingExplorer(false);
            }}
            className="ide-sash-v -ml-[2px] -mr-[2px]"
          />
        </>
      )}

      {/* Main Multi-Tab Monaco Code Editor Area */}
      <div className="flex-1 flex flex-col min-w-0 bg-[#181818]">
        {/* Editor File Tabs + Code-to-Design Sync / Save Action */}
        <div className="h-8 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between px-1 gap-1.5 shrink-0 min-w-0">
          <div
            role="tablist"
            aria-label="Açık proje dosyaları"
            className="flex items-center h-full flex-1 min-w-0 overflow-x-auto"
          >
            {tabFiles.map((file) => {
              const isTabActive = file.path === activeFile?.path;
              const tabDirty =
                draftsByPath[file.path] !== undefined && draftsByPath[file.path] !== file.content;
              return (
                <div
                  key={file.path}
                  className={`group h-full flex items-center border-r border-[#2B2D30] transition-colors shrink-0 ${
                    isTabActive
                      ? 'bg-[#181818] text-[#E2E4E8] border-t-2 border-t-[#4D78A8] font-medium'
                      : 'text-[#8A8E96] hover:text-[#D4D6DC] hover:bg-[#232529]'
                  }`}
                >
                  <button
                    role="tab"
                    aria-selected={isTabActive}
                    type="button"
                    onClick={() => onSelectFile(file.path)}
                    className="h-full pl-2.5 pr-1.5 flex items-center gap-1.5 text-xs whitespace-nowrap cursor-pointer"
                  >
                    {getFileIcon(file.name)}
                    <span className="font-mono text-[11px]">{file.name}</span>
                    {tabDirty && (
                      <span
                        title="Kaydedilmemiş değişiklikler"
                        className="w-1.5 h-1.5 rounded-full bg-[#C4A46D]"
                      />
                    )}
                  </button>
                  {tabFiles.length > 1 && (
                    <button
                      type="button"
                      aria-label={`${file.name} sekmesini kapat`}
                      onClick={(e) => handleCloseTab(e, file.path)}
                      className="pr-1.5 pl-0.5 h-full flex items-center text-[#6E727A] hover:text-[#E2E4E8] opacity-60 group-hover:opacity-100 cursor-pointer"
                    >
                      <X className="w-3 h-3" />
                    </button>
                  )}
                </div>
              );
            })}
          </div>

          {activeFile && (
            <div className="flex items-center gap-1 pr-1 shrink-0">
              {syntaxSnap && (
                <button
                  type="button"
                  data-testid="syntax-outline-toggle"
                  onClick={() => setOutlineOpen((v) => !v)}
                  className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-sm text-[11px] font-medium transition-colors whitespace-nowrap shrink-0 cursor-pointer border ${
                    outlineOpen
                      ? 'bg-[#2B5B84] text-[#E8ECEF] border-[#3B6EA5]'
                      : 'bg-[#25272B] text-[#9DA0A8] hover:text-[#DCDFE6] border-[#32343A]'
                  }`}
                >
                  AST ({syntaxSnap.symbols.length})
                </button>
              )}
              {(activeFile.isEntryUi || isDirty) && (
                <button
                  type="button"
                  onClick={() => handleApplyCodeSync()}
                  className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-sm text-[11px] font-medium transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                    isDirty
                      ? 'bg-[#2B5B84] text-[#E8ECEF] hover:bg-[#336996]'
                      : 'bg-[#25272B] text-[#9DA0A8] hover:text-[#DCDFE6] border border-[#32343A]'
                  }`}
                >
                  {isDirty ? (
                    <RefreshCw className="w-3 h-3" />
                  ) : (
                    <Check className="w-3 h-3 text-[#73A37E]" />
                  )}
                  {isDirty ? (activeFile.isEntryUi ? 'Kodu Uygula' : 'Kaydet') : 'AST Senkronize'}
                </button>
              )}
            </div>
          )}
        </div>

        {/* Highlighted Jump Notification Strip */}
        {highlightedLine && activeFile && (
          <div className="px-3 py-1 bg-[#222B35] border-b border-[#34495E] flex items-center justify-between gap-2 text-[11.5px] shrink-0">
            <div className="flex items-center gap-2 text-[#C8D6E5] truncate">
              <span className="font-mono font-semibold">Satır {highlightedLine}:</span>
              <span className="truncate">{highlightReason || 'Görsel bileşen kod satırı odaklandı'}</span>
            </div>
            <span className="text-[11px] font-mono text-[#8A99AD] shrink-0">{activeFile.path}</span>
          </div>
        )}

        {/* Rust Language Intelligence Toolbar */}
        <RustLspTools
          workspaceRoot={project.diskRootPath}
          activeFilePath={activeFile?.path}
          cursorLine={cursorPos.line}
          cursorColumn={cursorPos.column}
          primarySession={primaryLsp}
          onNavigateToLocation={(relPath, line) => {
            handleSelectAndOpenTab(relPath);
            setLspJumpLine({ path: relPath, line });
          }}
          onAppliedEdit={(appliedFiles) => {
            const changed = new Set(appliedFiles);
            setDraftsByPath((prev) =>
              Object.fromEntries(Object.entries(prev).filter(([p]) => !changed.has(p)))
            );
            onDiskReload?.();
          }}
          onLog={onGitLog}
        />

        {/* Tree-sitter AST Symbol Outline Drawer */}
        {outlineOpen && syntaxSnap && activeFile && (
          <div
            data-testid="syntax-outline-panel"
            className="px-3 py-1.5 bg-[#16171A] border-b border-[#2B2D30] max-h-32 overflow-y-auto text-[11px] space-y-0.5 shrink-0"
          >
            <div className="flex items-center justify-between text-[#8E939D]">
              <span>
                Tree-sitter Semboller ({syntaxSnap.symbols.length})
                {syntaxSnap.incremental ? ' · artımlı' : ''}
                {syntaxSnap.hasErrors ? ` · ${syntaxSnap.errorCount} sözdizimi hatası` : ''}
              </span>
              <button
                type="button"
                onClick={() => setOutlineOpen(false)}
                className="text-[#8E939D] hover:text-white cursor-pointer"
              >
                <X className="w-3 h-3" />
              </button>
            </div>
            {syntaxSnap.symbols.map((sym, idx) => (
              <div key={`${sym.name}-${sym.startLine}-${idx}`}>
                <button
                  type="button"
                  data-testid="syntax-outline-item"
                  onClick={() => setLspJumpLine({ path: activeFile.path, line: sym.startLine })}
                  className="block w-full text-left font-mono text-[#C8D6E5] hover:text-white cursor-pointer"
                >
                  <span className="text-[#7CA7D9]">{sym.kind}</span> {sym.name}{' '}
                  <span className="text-[#6D717A]">:{sym.startLine}</span>
                </button>
                {sym.children.map((ch, cidx) => (
                  <button
                    key={`${ch.name}-${ch.startLine}-${cidx}`}
                    type="button"
                    data-testid="syntax-outline-item"
                    onClick={() => setLspJumpLine({ path: activeFile.path, line: ch.startLine })}
                    className="block w-full text-left pl-4 font-mono text-[#9AA0AA] hover:text-white cursor-pointer"
                  >
                    <span className="text-[#73A37E]">{ch.kind}</span> {ch.name}{' '}
                    <span className="text-[#6D717A]">:{ch.startLine}</span>
                  </button>
                ))}
              </div>
            ))}
          </div>
        )}

        {/* Monaco Code Editor Surface */}
        <div className="flex-1 min-h-0 overflow-hidden">
          {activeFile ? (
            <MonacoCodeEditor
              filePath={activeFile.path}
              language={activeFile.language}
              value={currentDraft}
              fontSize={editorFontSize}
              fontFamily={monoFontFamily}
              highlightedLine={
                lspJumpLine && lspJumpLine.path === activeFile.path
                  ? lspJumpLine.line
                  : highlightedLine
              }
              diagnostics={activeDiagnostics}
              workspaceRoot={project.diskRootPath}
              workspaceFiles={workspaceAssetFiles}
              readOnly={Boolean(activeFile.readOnly)}
              wordWrap={wordWrap}
              showMinimap={showMinimap}
              onAssetImported={(res) => {
                if (res.copiedIntoProject) {
                  if (onRefreshFileTree) {
                    onRefreshFileTree();
                  } else {
                    onDiskReload?.();
                  }
                }
                onGitLog?.(
                  'success',
                  res.copiedIntoProject
                    ? `Varlık projeye kopyalandı: ${res.workspaceRelPath} -> ${res.relativePath}`
                    : `Varlık yolu eklendi: ${res.relativePath}`
                );
              }}
              onEditorMessage={onGitLog}
              onNavigateToLocation={(relPath, line) => {
                handleSelectAndOpenTab(relPath);
                setLspJumpLine({ path: relPath, line });
              }}
              onChange={(nextVal) => {
                void lspClient.syncChange(
                  project.diskRootPath,
                  activeFile.path,
                  activeFile.language,
                  nextVal
                );
                setDraftsByPath((prev) => {
                  if (nextVal === activeFile.content) {
                    const next = { ...prev };
                    delete next[activeFile.path];
                    return next;
                  }
                  return { ...prev, [activeFile.path]: nextVal };
                });
              }}
              onSaveShortcut={(latest) => {
                handleApplyCodeSync(latest);
              }}
              onCursorChange={(line, column) => setCursorPos({ line, column })}
            />
          ) : null}
        </div>

        {/* Editor Breadcrumb Footer */}
        <div className="h-6 px-3 bg-[#1E1F22] border-t border-[#2B2D30] flex items-center justify-between text-[11px] text-[#858992] font-mono shrink-0">
          <div className="truncate min-w-0">
            {project.name} / {activeFile?.path}
            {project.diskRootPath ? ' · Disk' : ''}
            {enclosingChain.length > 0 && (
              <span data-testid="syntax-breadcrumb" className="text-[#7CA7D9]">
                {' '}
                › {enclosingChain.map((s) => s.name).join(' › ')}
              </span>
            )}
          </div>
          <div className="flex items-center gap-3 shrink-0">
            {primaryLsp && (
              <span
                data-testid="lsp-status-badge"
                data-lsp-state={primaryLsp.state}
                className={
                  primaryLsp.state === 'ready'
                    ? 'text-[#73A37E]'
                    : primaryLsp.state === 'crashed'
                      ? 'text-[#E0A8AC]'
                      : 'text-[#8A99AD]'
                }
              >
                LSP:{' '}
                {primaryLsp.state === 'ready'
                  ? `hazır${activeDiagnostics.length > 0 ? ` (${activeDiagnostics.length})` : ''}`
                  : primaryLsp.state === 'crashed'
                    ? 'çöktü'
                    : primaryLsp.state}
              </span>
            )}
            <span>
              Sat {cursorPos.line}, Süt {cursorPos.column}
            </span>
            <span>{codeLines.length} satır</span>
            <span>UTF-8</span>
          </div>
        </div>
      </div>
    </div>
  );
};
