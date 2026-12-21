import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  ActiveProject,
  AiPermissionLevel,
  GitCheckpoint,
  IdePreferences,
  OutputLogEntry,
  PanelLayoutSizes,
  PendingAiPatch,
  ProjectTemplate,
  VisualDocument,
  VisualNode,
  WidgetType,
  WorkloadItem,
} from './types/ide';
import {
  createWidgetNode,
  INITIAL_WORKLOADS,
  PROJECT_TEMPLATES,
} from './engine/ideData';
import {
  buildBlazeAiResponse,
  createInitialProject,
  generateProjectFiles,
  getEntryFilePath,
  parseCodeToDocument,
} from './engine/codeSync';
import {
  isFreeformHtmlDocument,
  isHtmlFilePath,
  shouldRunSchemaSyncOnSave,
} from './engine/livePreviewHelpers';
import {
  clampPanelLayout,
  DEFAULT_PANEL_LAYOUT,
  DEFAULT_PREFERENCES,
  resolveMonoFontStack,
  resolveUiFontStack,
} from './engine/layoutMath';
import { WelcomeAndInstaller } from './components/WelcomeAndInstaller';
import { ProjectWizardModal } from './components/ProjectWizardModal';
import { IdeThemeId, IdeTopToolbar } from './components/IdeTopToolbar';
import { CommandPaletteModal, PaletteCommand, PaletteMode } from './components/CommandPaletteModal';
import { LeftCodePane, LeftSidebarTab } from './components/LeftCodePane';
import { RightDesignerPane } from './components/RightDesignerPane';
import { BottomPanels } from './components/BottomPanels';
import { SettingsModal } from './components/SettingsModal';
import {
  BlazeMotionCapabilities,
  BlazeStreamTokenEvent,
  DiscoveredPlugin,
  formatStudioError,
  FsWatchEvent,
  isTauriRuntime,
  listenStudioEvent,
  LlmRuntimeStatus,
  OpenedProjectSnapshot,
  RecentProjectEntry,
  studioApi,
} from './engine/tauriBridge';

interface HistorySnapshot {
  document: VisualDocument;
  customUserCode: string;
}

const WORKLOADS_STORAGE_KEY = 'universe_motion_workloads_v3';
const PREFERENCES_STORAGE_KEY = 'universe_motion_prefs_v1';
const LAYOUT_STORAGE_KEY = 'universe_motion_layout_v2';

function mergeSavedWorkloads(savedRaw: string | null): WorkloadItem[] {
  if (!savedRaw) return INITIAL_WORKLOADS;
  try {
    const saved = JSON.parse(savedRaw) as WorkloadItem[];
    if (!Array.isArray(saved)) return INITIAL_WORKLOADS;
    const savedMap = new Map(saved.map((w) => [w.id, w]));
    return INITIAL_WORKLOADS.map((def) => {
      const prev = savedMap.get(def.id);
      if (!prev) return def;
      const prevDeps = new Map(prev.dependencies?.map((d) => [d.id, d]) || []);
      return {
        ...def,
        selected: Boolean(prev.selected),
        installed: Boolean(prev.installed),
        dependencies: def.dependencies.map((d) => {
          const pd = prevDeps.get(d.id);
          return pd ? { ...d, installed: Boolean(pd.installed) } : d;
        }),
      };
    });
  } catch {
    return INITIAL_WORKLOADS;
  }
}

function formatTime(): string {
  return new Date().toLocaleTimeString('tr-TR', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
}

export default function App() {
  const isAutostart = useMemo(() => {
    if (typeof window === 'undefined') return false;
    return new URLSearchParams(window.location.search).get('autostart') === '1';
  }, []);

  // User Typography & Grid Preferences (Stock default: Google Sans Flex)
  const [preferences, setPreferences] = useState<IdePreferences>(() => {
    try {
      const saved = localStorage.getItem(PREFERENCES_STORAGE_KEY);
      if (saved) return { ...DEFAULT_PREFERENCES, ...JSON.parse(saved) };
    } catch {
      // ignore storage errors
    }
    return DEFAULT_PREFERENCES;
  });

  useEffect(() => {
    const root = document.documentElement;
    root.style.setProperty('--font-sans', resolveUiFontStack(preferences.uiFont));
    root.style.setProperty('--font-mono', resolveMonoFontStack(preferences.monoFont));
    root.style.setProperty('--editor-font-size', `${preferences.editorFontSize}px`);
    try {
      localStorage.setItem(PREFERENCES_STORAGE_KEY, JSON.stringify(preferences));
    } catch {
      // ignore storage errors
    }
  }, [preferences]);

  // Resizable Workspace Window / Panel Dimensions
  const [panelLayout, setPanelLayout] = useState<PanelLayoutSizes>(() => {
    try {
      const saved = localStorage.getItem(LAYOUT_STORAGE_KEY);
      if (saved) return clampPanelLayout(JSON.parse(saved), DEFAULT_PANEL_LAYOUT);
    } catch {
      // ignore storage errors
    }
    return DEFAULT_PANEL_LAYOUT;
  });

  useEffect(() => {
    try {
      localStorage.setItem(LAYOUT_STORAGE_KEY, JSON.stringify(panelLayout));
    } catch {
      // ignore storage errors
    }
  }, [panelLayout]);

  const updateLayout = (partial: Partial<PanelLayoutSizes>) => {
    setPanelLayout((prev) => clampPanelLayout(partial, prev));
  };

  const [settingsOpen, setSettingsOpen] = useState(false);

  const [workloads, setWorkloads] = useState<WorkloadItem[]>(() => {
    try {
      return mergeSavedWorkloads(localStorage.getItem(WORKLOADS_STORAGE_KEY));
    } catch {
      return INITIAL_WORKLOADS;
    }
  });

  useEffect(() => {
    try {
      localStorage.setItem(WORKLOADS_STORAGE_KEY, JSON.stringify(workloads));
    } catch {
      // ignore storage errors
    }
  }, [workloads]);

  const [screen, setScreen] = useState<'welcome' | 'ide'>(isAutostart ? 'ide' : 'welcome');
  const [wizardOpen, setWizardOpen] = useState(false);
  const [wizardInitialTemplate, setWizardInitialTemplate] = useState<ProjectTemplate | undefined>(
    undefined
  );

  // SDK / Workload Installer Simulation State
  const [isInstalling, setIsInstalling] = useState(false);
  const [installProgress, setInstallProgress] = useState(0);
  const [installStatusText, setInstallStatusText] = useState('');

  // Active Project & IDE Workspace State
  const [project, setProject] = useState<ActiveProject>(() =>
    createInitialProject(PROJECT_TEMPLATES[0], 'YeniProje', '~/Projects/YeniProje', undefined, { blank: true })
  );
  const activeDiskRootRef = useRef<string | undefined>(project.diskRootPath);
  activeDiskRootRef.current = project.diskRootPath;
  const codeSyncSeqRef = useRef<number>(0);
  const [hasOpenedIdeOnce, setHasOpenedIdeOnce] = useState<boolean>(isAutostart);
  const [activeFilePath, setActiveFilePath] = useState<string>(() =>
    getEntryFilePath(PROJECT_TEMPLATES[0].framework)
  );
  const [selectedNodeId, setSelectedNodeId] = useState<string | null>(null);
  const [highlightedLine, setHighlightedLine] = useState<number | null>(null);
  const [highlightReason, setHighlightReason] = useState<string | null>(null);
  const [designerMode, setDesignerMode] = useState<'design' | 'blueprint' | 'live'>('design');
  const [liveDraftBuffers, setLiveDraftBuffers] = useState<Record<string, string>>({});
  const [previewSyncRevision, setPreviewSyncRevision] = useState<number>(0);
  const manualDesignerModeFilesRef = useRef<Record<string, boolean>>({});
  const lastPreviewProjectKeyRef = useRef<string>('');
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [paletteMode, setPaletteMode] = useState<PaletteMode>('commands');
  const [autoSave, setAutoSave] = useState<boolean>(() => {
    try {
      return localStorage.getItem('universe_motion_autosave_v1') === '1';
    } catch {
      return false;
    }
  });
  const [wordWrap, setWordWrap] = useState<boolean>(() => {
    try {
      return localStorage.getItem('universe_motion_wordwrap_v1') === '1';
    } catch {
      return false;
    }
  });
  const [showMinimap, setShowMinimap] = useState<boolean>(() => {
    try {
      return localStorage.getItem('universe_motion_minimap_v1') === '1';
    } catch {
      return false;
    }
  });
  const [showRightDesigner, setShowRightDesigner] = useState<boolean>(true);
  const [showBottomPanel, setShowBottomPanel] = useState<boolean>(true);
  const [buildProfile, setBuildProfile] = useState<'Debug' | 'Release'>('Debug');
  const [requestedBottomTab, setRequestedBottomTab] = useState<{
    tab: 'output' | 'terminal' | 'lsp' | 'tools';
    seq: number;
  } | null>(null);

  useEffect(() => {
    try {
      localStorage.setItem('universe_motion_autosave_v1', autoSave ? '1' : '0');
    } catch {
      // ignore
    }
  }, [autoSave]);

  useEffect(() => {
    try {
      localStorage.setItem('universe_motion_wordwrap_v1', wordWrap ? '1' : '0');
    } catch {
      // ignore
    }
  }, [wordWrap]);

  useEffect(() => {
    try {
      localStorage.setItem('universe_motion_minimap_v1', showMinimap ? '1' : '0');
    } catch {
      // ignore
    }
  }, [showMinimap]);

  const dispatchEditorCmd = (action: string, line?: number) => {
    window.dispatchEvent(new CustomEvent('blaze:editor-command', { detail: { action, line } }));
  };

  const dispatchLeftCmd = (detail: {
    type: string;
    tab?: LeftSidebarTab;
    replaceMode?: boolean;
    resolve?: () => void;
  }) => {
    window.dispatchEvent(new CustomEvent('blaze:left-pane-command', { detail }));
  };

  const flushLeftSave = (type: 'save-active' | 'save-all'): Promise<void> =>
    new Promise((resolve) => {
      let settled = false;
      const done = () => {
        if (!settled) {
          settled = true;
          resolve();
        }
      };
      // Timeout fallback if LeftCodePane is unmounted (e.g., Welcome screen)
      window.setTimeout(done, 800);
      dispatchLeftCmd({ type, resolve: done });
    });

  const globalShortcutHandlersRef = useRef<{
    smartRun: () => void;
    openBrowser: () => void;
    build: () => void;
    openExternalFile: () => void;
    quit: () => void;
  }>({
    smartRun: () => {},
    openBrowser: () => {},
    build: () => {},
    openExternalFile: () => {},
    quit: () => {},
  });

  const dispatchTerminalCmd = (detail: { type: 'new-session' | 'run-text'; text?: string }) => {
    window.dispatchEvent(new CustomEvent('blaze:terminal-command', { detail }));
  };
  const [activeTheme, setActiveTheme] = useState<IdeThemeId>(() => {
    try {
      const saved = localStorage.getItem('universe_motion_theme_v1') as IdeThemeId | null;
      if (saved && ['blaze-dark', 'vscode-dark', 'android-darcula', 'midnight-obsidian'].includes(saved)) {
        return saved;
      }
    } catch {
      // ignore
    }
    return 'blaze-dark';
  });

  useEffect(() => {
    document.documentElement.dataset.ideTheme = activeTheme;
    try {
      localStorage.setItem('universe_motion_theme_v1', activeTheme);
    } catch {
      // ignore
    }
  }, [activeTheme]);

  useEffect(() => {
    const onGlobalKey = (e: KeyboardEvent) => {
      const mod = e.ctrlKey || e.metaKey;
      const key = e.key.toLowerCase();
      if (mod && e.shiftKey && key === 'p') {
        e.preventDefault();
        setPaletteMode('commands');
        setPaletteOpen(true);
      } else if (mod && !e.shiftKey && key === 'p') {
        e.preventDefault();
        setPaletteMode('files');
        setPaletteOpen(true);
      } else if (mod && e.shiftKey && key === 'o') {
        e.preventDefault();
        setPaletteMode('symbols');
        setPaletteOpen(true);
      } else if (mod && !e.shiftKey && key === 'o') {
        e.preventDefault();
        globalShortcutHandlersRef.current.openExternalFile();
      } else if (mod && !e.shiftKey && key === 'g') {
        e.preventDefault();
        setPaletteMode('line');
        setPaletteOpen(true);
      } else if (mod && e.key === ',') {
        e.preventDefault();
        setSettingsOpen(true);
      } else if (mod && e.shiftKey && key === 'n') {
        e.preventDefault();
        setWizardOpen(true);
      } else if (mod && !e.shiftKey && key === 'n') {
        e.preventDefault();
        dispatchLeftCmd({ type: 'new-file' });
      } else if (mod && e.shiftKey && key === 's') {
        e.preventDefault();
        dispatchLeftCmd({ type: 'save-as' });
      } else if (mod && e.shiftKey && key === 'f') {
        e.preventDefault();
        dispatchLeftCmd({ type: 'open-sidebar', tab: 'search', replaceMode: false });
      } else if (mod && e.shiftKey && key === 'h') {
        e.preventDefault();
        dispatchLeftCmd({ type: 'open-sidebar', tab: 'search', replaceMode: true });
      } else if (mod && e.shiftKey && key === 'e') {
        e.preventDefault();
        dispatchLeftCmd({ type: 'open-sidebar', tab: 'explorer' });
      } else if (mod && e.shiftKey && key === 'x') {
        e.preventDefault();
        dispatchLeftCmd({ type: 'open-sidebar', tab: 'extensions' });
      } else if (mod && e.shiftKey && key === 'b') {
        e.preventDefault();
        globalShortcutHandlersRef.current.build();
      } else if (mod && !e.shiftKey && key === 'b') {
        e.preventDefault();
        dispatchLeftCmd({ type: 'toggle-sidebar' });
      } else if (mod && !e.shiftKey && key === 'w') {
        e.preventDefault();
        dispatchLeftCmd({ type: 'close-active-tab' });
      } else if (mod && !e.shiftKey && key === 'q') {
        e.preventDefault();
        globalShortcutHandlersRef.current.quit();
      } else if (e.key === 'F5' && mod) {
        e.preventDefault();
        globalShortcutHandlersRef.current.openBrowser();
      } else if (e.key === 'F5' && !mod && !e.shiftKey) {
        e.preventDefault();
        globalShortcutHandlersRef.current.smartRun();
      } else if (mod && e.key === '`') {
        e.preventDefault();
        setShowBottomPanel(true);
        setRequestedBottomTab((p) => ({ tab: 'terminal', seq: (p?.seq ?? 0) + 1 }));
      } else if (e.altKey && !mod && key === 'z') {
        e.preventDefault();
        setWordWrap((w) => !w);
      } else if (mod && (e.key === '=' || e.key === '+')) {
        e.preventDefault();
        setPreferences((p) => ({ ...p, editorFontSize: Math.min(28, p.editorFontSize + 1) }));
      } else if (mod && e.key === '-') {
        e.preventDefault();
        setPreferences((p) => ({ ...p, editorFontSize: Math.max(10, p.editorFontSize - 1) }));
      }
    };
    window.addEventListener('keydown', onGlobalKey);
    return () => window.removeEventListener('keydown', onGlobalKey);
  }, []);

  // Main Splitters & 2D Corner Resize States
  const ideShellRef = useRef<HTMLDivElement>(null);
  const upperWorkspaceRef = useRef<HTMLElement>(null);
  const [resizingMainVertical, setResizingMainVertical] = useState(false);
  const [resizingBottomHorizontal, setResizingBottomHorizontal] = useState(false);
  const [resizingCenterCorner, setResizingCenterCorner] = useState(false);

  // Shared Undo / Redo across Visual Designer & Code Editor
  const [undoStack, setUndoStack] = useState<HistorySnapshot[]>([]);
  const [redoStack, setRedoStack] = useState<HistorySnapshot[]>([]);

  // Git Checkpoints
  const [checkpoints, setCheckpoints] = useState<GitCheckpoint[]>(() => {
    const initial = createInitialProject(PROJECT_TEMPLATES[0], 'BlazeAuthPortal');
    return [
      {
        id: 'cp-init',
        label: 'Proje başlangıç şablonu (Initial Commit)',
        timestamp: formatTime(),
        documentSnapshot: initial.document,
        customUserCodeSnapshot: initial.customUserCode,
      },
    ];
  });

  // Output Console Logs
  const [logs, setLogs] = useState<OutputLogEntry[]>(() => [
    {
      id: 'log-1',
      timestamp: formatTime(),
      source: 'BlazeCore',
      level: 'info',
      message: 'Universe Motion Studio çekirdeği başlatıldı (Çevrimdışı LSP & UI Schema hazır).',
    },
    {
      id: 'log-2',
      timestamp: formatTime(),
      source: 'Designer',
      level: 'success',
      message: 'Görsel tasarım şeması ve kaynak kod satır haritası (Source Map) eşleştirildi.',
    },
  ]);

  // Tauri 2 Runtime Integration State (Real SDK Probe, Blaze AI Motion, Recent Disk Projects, Plugins)
  const [defaultProjectsDir, setDefaultProjectsDir] = useState<string>('~/Projects');
  const [recentDiskProjects, setRecentDiskProjects] = useState<RecentProjectEntry[]>([]);
  const [blazeCapabilities, setBlazeCapabilities] = useState<BlazeMotionCapabilities | null>(null);
  const [installedPlugins, setInstalledPlugins] = useState<DiscoveredPlugin[]>([]);

  const reloadInstalledPlugins = () => {
    if (!isTauriRuntime()) return;
    studioApi
      .pluginsList(project.diskRootPath)
      .then(setInstalledPlugins)
      .catch(() => {});
  };

  useEffect(() => {
    reloadInstalledPlugins();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [project.diskRootPath, screen]);

  useEffect(() => {
    if (isTauriRuntime()) {
      studioApi.listRecentProjects().then(setRecentDiskProjects).catch(() => {});
    }
  }, [screen]);

  // BlazeAI Local Assistant State (Connected to Blaze AI Motion)
  const [aiModel, setAiModel] = useState('qwen3.5:9b');
  const [aiPersonaId, setAiPersonaId] = useState<string>('persephone');
  const [llmRuntimeStatus, setLlmRuntimeStatus] = useState<LlmRuntimeStatus | null>(null);
  const [isAiStreaming, setIsAiStreaming] = useState(false);
  const activeStreamReqRef = useRef<string | null>(null);
  const [permissionLevel, setPermissionLevel] = useState<AiPermissionLevel>(2);
  const [aiMessages, setAiMessages] = useState<
    Array<{ id: string; role: 'user' | 'assistant'; text: string; personaName?: string }>
  >([
    {
      id: 'ai-welcome',
      role: 'assistant',
      personaName: 'Persephone',
      text: 'Blaze AI Motion köprüsü hazır (Persephone · Stolas · Köz, Seviye 2: Diff Onaylı Güvenli Mod). İzin vermediğiniz hiçbir dosya değiştirilmez.',
    },
  ]);
  const [pendingPatch, setPendingPatch] = useState<PendingAiPatch | null>(null);

  const appendLog = (
    source: OutputLogEntry['source'],
    level: OutputLogEntry['level'],
    message: string
  ) => {
    setLogs((prev) => [
      ...prev,
      {
        id: `log-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`,
        timestamp: formatTime(),
        source,
        level,
        message,
      },
    ]);
  };

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let disposed = false;
    let unlisten: (() => void) | undefined;

    (async () => {
      try {
        const health = await studioApi.healthCheck();
        if (disposed) return;
        setDefaultProjectsDir(health.defaultProjectsDir);
        appendLog(
          'BlazeCore',
          'success',
          `Tauri 2 Rust çekirdeği bağlandı (v${health.version}) · Blaze AI Motion: ${health.blazeaiMotionDir}`
        );
      } catch (err) {
        if (!disposed) {
          appendLog('BlazeCore', 'warn', `Rust çekirdek bilgisi alınamadı: ${String(err)}`);
        }
      }

      try {
        const probed = await studioApi.probeEnvironment();
        if (disposed) return;
        const probeMap = new Map(probed.map((p) => [p.id, p]));
        setWorkloads((prev) =>
          prev.map((wl) => ({
            ...wl,
            dependencies: wl.dependencies.map((d) => {
              const hit = probeMap.get(d.id);
              if (!hit) return d;
              return {
                ...d,
                installed: hit.installed,
                version: hit.version ? hit.version.slice(0, 28) : d.version,
              };
            }),
          }))
        );
      } catch {
        // ignore probe error
      }

      try {
        const caps = await studioApi.discoverBlazeMotion();
        if (disposed) return;
        setBlazeCapabilities(caps);
        if (caps.localModels.length > 0) {
          setAiModel(caps.localModels[0].id);
        }
        const personaNames = caps.personas?.map((p) => p.name).join(', ') || 'Persephone, Stolas, Köz';
        appendLog(
          'BlazeAI',
          'info',
          `Blaze AI Motion keşfi: ${caps.localModels.length} yerel model, ${caps.apiModels.length} API modeli, karakterler=[${personaNames}], hafıza=${caps.memory.memoryAvailable ? 'aktif' : 'yok'}`
        );
      } catch {
        // ignore blazeai discovery error
      }

      try {
        const rt = await studioApi.blazeaiProbeRuntimes();
        if (!disposed) setLlmRuntimeStatus(rt);
      } catch {
        // ignore runtime probe error
      }

      try {
        const unlistenToken = await listenStudioEvent<BlazeStreamTokenEvent>('blazeai://token', (ev) => {
          if (!ev.delta) return;
          setAiMessages((prev) => {
            const targetId = `stream-${ev.requestId}`;
            const idx = prev.findIndex((m) => m.id === targetId);
            if (idx === -1) return prev;
            const updated = [...prev];
            updated[idx] = { ...updated[idx], text: updated[idx].text + ev.delta };
            return updated;
          });
        });
        if (disposed) {
          unlistenToken();
        } else {
          const prevUnlisten = unlisten;
          unlisten = () => {
            prevUnlisten?.();
            unlistenToken();
          };
        }
      } catch {
        // ignore token listener error
      }

      try {
        const recents = await studioApi.listRecentProjects();
        if (!disposed) setRecentDiskProjects(recents);
      } catch {
        // ignore recent list error
      }

      try {
        const fn = await listenStudioEvent<FsWatchEvent>('fs://changed', (ev) => {
          const root = activeDiskRootRef.current;
          if (root) {
            void studioApi.readTree(root).then((nextTree) => {
              setProject((p) => (p.diskRootPath === root ? { ...p, fileTree: nextTree } : p));
            });
          }
          appendLog('BlazeCore', 'info', `Dosya izleyici (${ev.kind}): ${ev.paths.slice(0, 3).join(', ')}`);
        });
        if (disposed) {
          fn();
        } else {
          const prevUnlisten = unlisten;
          unlisten = () => {
            prevUnlisten?.();
            fn();
          };
        }
      } catch {
        // ignore event listener error
      }
    })();

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const persistFilesToDisk = async (diskRootPath: string | undefined, filesToSave: Array<{ path: string; content: string }>) => {
    if (!diskRootPath || !isTauriRuntime()) return;
    try {
      for (const f of filesToSave) {
        await studioApi.writeFile(diskRootPath, f.path, f.content);
      }
    } catch (err) {
      appendLog('BlazeCore', 'error', `Diske yazma hatası: ${String(err)}`);
    }
  };

  const applyProjectDocumentUpdate = (
    nextDoc: VisualDocument,
    nextCustomCode: string,
    recordUndo = true
  ) => {
    if (recordUndo) {
      setUndoStack((prev) => [
        ...prev.slice(-24),
        { document: project.document, customUserCode: project.customUserCode },
      ]);
      setRedoStack([]);
    }
    const { files, lineMappings } = generateProjectFiles(
      project.name,
      project.packageId,
      project.template,
      nextDoc,
      nextCustomCode
    );
    const mergedFiles = files.map((genFile) => {
      const existingCustom = project.files.find(
        (ef) => ef.path === genFile.path && !ef.isEntryUi && !ef.isSchema
      );
      return existingCustom || genFile;
    });
    const extraFiles = project.files.filter((ef) => !files.some((gf) => gf.path === ef.path));
    const finalFiles = [...mergedFiles, ...extraFiles];

    setProject((prev) => ({
      ...prev,
      document: nextDoc,
      customUserCode: nextCustomCode,
      files: finalFiles,
      lineMappings,
    }));

    if (project.diskRootPath) {
      const generatedTargets = finalFiles.filter((f) => f.isEntryUi || f.isSchema);
      void persistFilesToDisk(project.diskRootPath, generatedTargets);
    }
  };

  const createCheckpoint = (label: string, doc = project.document, custom = project.customUserCode) => {
    const cp: GitCheckpoint = {
      id: `cp-${Date.now()}`,
      label,
      timestamp: formatTime(),
      documentSnapshot: doc,
      customUserCodeSnapshot: custom,
    };
    setCheckpoints((prev) => [cp, ...prev]);
    if (project.diskRootPath && isTauriRuntime()) {
      void studioApi
        .createCheckpoint(project.diskRootPath, label)
        .then((gitCp) => {
          appendLog('BlazeCore', 'success', `Git Checkpoint (${gitCp.shortOid}): "${label}"`);
        })
        .catch((err) => {
          appendLog('BlazeCore', 'warn', `Yerel Git checkpoint uyarısı: ${String(err)}`);
        });
    } else {
      appendLog('BlazeCore', 'info', `Git Checkpoint oluşturuldu: "${label}"`);
    }
  };

  // Workloads & Missing SDK Installation Handler
  const handleToggleWorkload = (workloadId: string) => {
    setWorkloads((prev) =>
      prev.map((w) => (w.id === workloadId ? { ...w, selected: !w.selected } : w))
    );
  };

  const handleToggleDependency = (workloadId: string, depId: string) => {
    setWorkloads((prev) =>
      prev.map((w) =>
        w.id === workloadId
          ? {
              ...w,
              selected: true,
              dependencies: w.dependencies.map((d) =>
                d.id === depId && !d.required ? { ...d, installed: !d.installed } : d
              ),
            }
          : w
      )
    );
  };

  const handleInstallMissing = async (_targetWorkloadIds?: string[]) => {
    if (isInstalling) return;
    setIsInstalling(true);
    setInstallProgress(30);
    setInstallStatusText('Sistem PATH ve yerel SDK / LSP ikilileri taranıyor...');

    if (!isTauriRuntime()) {
      setInstallProgress(100);
      setInstallStatusText('Gerçek SDK taraması masaüstü (Tauri 2) çalışma zamanında yapılır.');
      setIsInstalling(false);
      return;
    }

    try {
      const probed = await studioApi.probeEnvironment();
      const probedMap = new Map(probed.map((p) => [p.id, p]));
      const foundCount = probed.filter((p) => p.installed).length;
      const missingCount = probed.filter((p) => !p.installed).length;
      setWorkloads((prev) =>
        prev.map((w) => {
          const nextDeps = w.dependencies.map((d) => {
            const p = probedMap.get(d.id);
            if (!p) return d;
            return {
              ...d,
              installed: p.installed,
              version: p.version || d.version,
            };
          });
          const allRequiredReady = nextDeps
            .filter((d) => d.required)
            .every((d) => d.installed);
          return {
            ...w,
            installed: allRequiredReady,
            dependencies: nextDeps,
          };
        })
      );
      setInstallProgress(100);
      const summary = `Gerçek sistem taraması tamamlandı: ${foundCount} kurulu, ${missingCount} eksik araç tespit edildi.`;
      setInstallStatusText(summary);
      appendLog('BlazeCore', missingCount === 0 ? 'success' : 'info', summary);
    } catch (err) {
      const msg = formatStudioError(err);
      setInstallStatusText(`Sistem tarama hatası: ${msg}`);
      appendLog('BlazeCore', 'error', `SDK tarama hatası: ${msg}`);
    } finally {
      setIsInstalling(false);
    }
  };

  const applyOpenedSnapshot = async (snapshot: OpenedProjectSnapshot) => {
    const matchedTemplate =
      PROJECT_TEMPLATES.find((t) => t.framework === snapshot.framework) || PROJECT_TEMPLATES[0];
    let nextProj = createInitialProject(
      matchedTemplate,
      snapshot.name,
      snapshot.rootPath,
      snapshot.packageId || matchedTemplate.defaultPackageId,
      { blank: true }
    );
    const hasSchema = Boolean(snapshot.schemaRaw);
    if (snapshot.schemaRaw) {
      try {
        const parsed = JSON.parse(snapshot.schemaRaw);
        if (parsed?.document?.nodes) {
          const { files, lineMappings } = generateProjectFiles(
            snapshot.name,
            snapshot.packageId || matchedTemplate.defaultPackageId,
            matchedTemplate,
            parsed.document as VisualDocument,
            nextProj.customUserCode
          );
          nextProj = {
            ...nextProj,
            document: parsed.document as VisualDocument,
            files,
            lineMappings,
          };
        }
      } catch {
        // fallback to blank schema
      }
    }

    const collectLeafPaths = (nodes: OpenedProjectSnapshot['tree'] | undefined): string[] => {
      if (!Array.isArray(nodes)) return [];
      const out: string[] = [];
      for (const n of nodes) {
        if (n.isDir) out.push(...collectLeafPaths(n.children));
        else out.push(n.path);
      }
      return out;
    };

    const diskPaths = collectLeafPaths(snapshot.tree).slice(0, 24);
    const loadedFiles = hasSchema || diskPaths.length === 0 ? [...nextProj.files] : [];
    for (const relPath of diskPaths) {
      try {
        const contentRes = await studioApi.readFile(snapshot.rootPath, relPath);
        const idx = loadedFiles.findIndex((f) => f.path === relPath);
        const lang = relPath.split('.').pop() || 'text';
        if (idx >= 0) {
          loadedFiles[idx] = { ...loadedFiles[idx], content: contentRes.content };
        } else {
          loadedFiles.push({
            path: relPath,
            name: relPath.split('/').pop() || relPath,
            language: lang,
            content: contentRes.content,
          });
        }
      } catch {
        // skip unreadable binary/large files
      }
    }

    const entryPath = getEntryFilePath(matchedTemplate.framework);
    const initialActive =
      loadedFiles.find((f) => f.path === entryPath)?.path || loadedFiles[0]?.path || entryPath;

    setProject({
      ...nextProj,
      diskRootPath: snapshot.rootPath,
      fileTree: snapshot.tree,
      files: loadedFiles,
    });
    setActiveFilePath(initialActive);
    setSelectedNodeId(nextProj.document.nodes[0]?.id || null);
    setHighlightedLine(null);
    setHighlightReason(null);
    setDesignerMode('design');
    setPendingPatch(null);
    setUndoStack([]);
    setRedoStack([]);
    setHasOpenedIdeOnce(true);
    setWizardOpen(false);
    setScreen('ide');
    appendLog('BlazeCore', 'success', `Diskten proje açıldı: ${snapshot.rootPath}`);
    studioApi.listRecentProjects().then(setRecentDiskProjects).catch(() => {});
  };

  const handleOpenDiskProject = async (explicitPath?: string) => {
    if (!isTauriRuntime()) {
      appendLog(
        'BlazeCore',
        'warn',
        'Klasör açma masaüstü (Tauri 2) çalışma zamanında aktif olur.'
      );
      return;
    }
    try {
      const targetPath = explicitPath || (await studioApi.pickFolder());
      if (!targetPath) return;
      const snapshot = await studioApi.openProject(targetPath);
      await applyOpenedSnapshot(snapshot);
    } catch (err) {
      appendLog('BlazeCore', 'error', `Klasör açılamadı: ${String(err)}`);
    }
  };

  // Start or Switch Project (returns error string if disk creation fails in Wizard)
  const launchProject = async (
    template: ProjectTemplate,
    projectName: string,
    location?: string,
    packageId?: string,
    initPerm: AiPermissionLevel = 2,
    openIfExists = false
  ): Promise<string | null> => {
    const resolvedFullLocation = location || `${defaultProjectsDir.replace(/\/$/, '')}/${projectName}`;
    const newProj = createInitialProject(template, projectName, resolvedFullLocation, packageId, { blank: true });
    const entryPath = getEntryFilePath(template.framework);

    if (isTauriRuntime()) {
      try {
        const cleanParent = resolvedFullLocation.endsWith(`/${projectName}`)
          ? resolvedFullLocation.slice(0, -(projectName.length + 1)) || defaultProjectsDir
          : defaultProjectsDir;
        const snapshot = await studioApi.createProject({
          name: projectName,
          parentDir: cleanParent,
          packageId: newProj.packageId,
          framework: template.framework,
          stage: template.stage,
          files: newProj.files.map((f) => ({ path: f.path, content: f.content })),
        });
        newProj.diskRootPath = snapshot.rootPath;
        newProj.location = snapshot.rootPath;
        newProj.fileTree = snapshot.tree;
        studioApi.listRecentProjects().then(setRecentDiskProjects).catch(() => {});
      } catch (err) {
        const errMsg = formatStudioError(err);
        if (openIfExists && errMsg.toLowerCase().includes('already exists')) {
          try {
            const expanded = resolvedFullLocation.startsWith('~/')
              ? `${defaultProjectsDir.replace(/\/Projects\/?$/, '')}/${resolvedFullLocation.slice(2)}`
              : resolvedFullLocation;
            const existingSnap = await studioApi.openProject(expanded);
            await applyOpenedSnapshot(existingSnap);
            return null;
          } catch (openErr) {
            const openMsg = formatStudioError(openErr);
            appendLog('BlazeCore', 'error', `Mevcut proje açılamadı: ${openMsg}`);
            return `Mevcut proje açılamadı: ${openMsg}`;
          }
        }
        const userFriendly = errMsg.toLowerCase().includes('already exists')
          ? `Hedef proje klasörü zaten dolu (${resolvedFullLocation}). Lütfen farklı bir proje adı seçin.`
          : `Disk projesi oluşturulamadı: ${errMsg}`;
        appendLog('BlazeCore', 'error', userFriendly);
        return userFriendly;
      }
    }

    setProject(newProj);
    setActiveFilePath(entryPath);
    setSelectedNodeId(newProj.document.nodes[4]?.id || newProj.document.nodes[0]?.id || null);
    setHighlightedLine(null);
    setHighlightReason(null);
    setDesignerMode('design');
    setPermissionLevel(initPerm);
    setPendingPatch(null);
    setUndoStack([]);
    setRedoStack([]);
    setCheckpoints([
      {
        id: `cp-init-${Date.now()}`,
        label: `${projectName} (${template.framework}) oluşturuldu`,
        timestamp: formatTime(),
        documentSnapshot: newProj.document,
        customUserCodeSnapshot: newProj.customUserCode,
      },
    ]);
    setHasOpenedIdeOnce(true);
    setWizardOpen(false);
    setScreen('ide');
    appendLog(
      'BlazeCore',
      'success',
      `"${projectName}" projesi ${template.name} şablonuyla diskte oluşturuldu (${newProj.diskRootPath || entryPath}).`
    );
    return null;
  };

  // Visual Designer Interactions
  const handleDoubleClickWidget = (nodeId: string) => {
    setSelectedNodeId(nodeId);
    const mapping = project.lineMappings[nodeId];
    const node = project.document.nodes.find((n) => n.id === nodeId);
    if (mapping) {
      setActiveFilePath(mapping.filePath);
      const targetLine = mapping.handlerLine || mapping.declarationLine;
      setHighlightedLine(targetLine);
      setHighlightReason(
        `"${nodeId}" (${node?.type}) çift tıklandı -> ${
          node?.events.click || node?.events.change || 'Bileşen tanımı'
        }`
      );
      appendLog(
        'Designer',
        'info',
        `Çift tıklama navigasyonu: ${nodeId} -> ${mapping.filePath}:${targetLine}`
      );
    }
  };

  const handleAddWidget = (type: WidgetType, dropX?: number, dropY?: number) => {
    const newNode = createWidgetNode(type, project.document.nodes.length, dropX, dropY);
    const nextDoc: VisualDocument = {
      ...project.document,
      nodes: [...project.document.nodes, newNode],
    };
    applyProjectDocumentUpdate(nextDoc, project.customUserCode);
    setSelectedNodeId(newNode.id);
    const entryPath = getEntryFilePath(project.template.framework);
    setActiveFilePath(entryPath);
    appendLog(
      'Designer',
      'success',
      `Araç kutusundan "${newNode.id}" (${type}) eklendi ve ${entryPath} kaynak koduna işlendi.`
    );
  };

  const handleUpdateNode = (nodeId: string, updater: (prev: VisualNode) => VisualNode) => {
    const nextDoc: VisualDocument = {
      ...project.document,
      nodes: project.document.nodes.map((n) => (n.id === nodeId ? updater(n) : n)),
    };
    applyProjectDocumentUpdate(nextDoc, project.customUserCode);
  };

  const handleUpdateCanvasMeta = (updater: (prev: VisualDocument) => VisualDocument) => {
    const nextDoc = updater(project.document);
    applyProjectDocumentUpdate(nextDoc, project.customUserCode);
  };

  const handleDeleteNode = (nodeId: string) => {
    const nextDoc: VisualDocument = {
      ...project.document,
      nodes: project.document.nodes.filter((n) => n.id !== nodeId),
    };
    applyProjectDocumentUpdate(nextDoc, project.customUserCode);
    setSelectedNodeId(null);
    appendLog('Designer', 'warn', `"${nodeId}" bileşeni görsel şemadan ve kaynak koddan kaldırıldı.`);
  };

  // Reset manual designer mode overrides when switching projects
  useEffect(() => {
    const key = `${project.name}::${project.diskRootPath ?? ''}`;
    if (lastPreviewProjectKeyRef.current !== key) {
      lastPreviewProjectKeyRef.current = key;
      manualDesignerModeFilesRef.current = {};
      setLiveDraftBuffers({});
      setPreviewSyncRevision((r) => r + 1);
    }
  }, [project.name, project.diskRootPath]);

  // Auto-switch to Live Real-Browser Preview when active HTML is freeform (no @node markers)
  const activeFileObjForPreview = useMemo(
    () => project.files.find((f) => f.path === activeFilePath) || project.files[0],
    [project.files, activeFilePath]
  );
  const activePreviewContent = activeFileObjForPreview
    ? liveDraftBuffers[activeFileObjForPreview.path] ?? activeFileObjForPreview.content
    : '';

  useEffect(() => {
    if (!activeFileObjForPreview) return;
    const isFreeform = isFreeformHtmlDocument(
      activeFileObjForPreview.path,
      activePreviewContent,
      project.document.nodes.length
    );
    if (isFreeform && !manualDesignerModeFilesRef.current[activeFileObjForPreview.path]) {
      setDesignerMode('live');
    }
  }, [
    activeFileObjForPreview?.path,
    activePreviewContent,
    project.document.nodes.length,
  ]);

  // Debounced sync of unsaved web buffers (.html/.htm/.css/.js) to LocalWebPreviewServer
  useEffect(() => {
    if (!isTauriRuntime() || !project.diskRootPath) return;
    const webBuffers: Record<string, string> = {};
    for (const f of project.files) {
      const lower = f.path.toLowerCase();
      if (
        lower.endsWith('.html') ||
        lower.endsWith('.htm') ||
        lower.endsWith('.css') ||
        lower.endsWith('.js') ||
        lower.endsWith('.mjs')
      ) {
        webBuffers[f.path] = liveDraftBuffers[f.path] ?? f.content;
      }
    }
    for (const [draftPath, draftContent] of Object.entries(liveDraftBuffers)) {
      const lower = draftPath.toLowerCase();
      if (
        lower.endsWith('.html') ||
        lower.endsWith('.htm') ||
        lower.endsWith('.css') ||
        lower.endsWith('.js') ||
        lower.endsWith('.mjs')
      ) {
        webBuffers[draftPath] = draftContent;
      }
    }
    if (Object.keys(webBuffers).length === 0) return;

    let cancelled = false;
    const root = project.diskRootPath;
    const timer = window.setTimeout(() => {
      void studioApi
        .studioSyncPreviewBuffers(root, webBuffers)
        .then(() => {
          if (!cancelled) {
            setPreviewSyncRevision((r) => r + 1);
          }
        })
        .catch(() => {});
    }, 220);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [project.diskRootPath, project.files, liveDraftBuffers]);

  const handleUserChangeDesignerMode = (nextMode: 'design' | 'blueprint' | 'live') => {
    if (activeFileObjForPreview) {
      manualDesignerModeFilesRef.current[activeFileObjForPreview.path] = true;
    }
    setDesignerMode(nextMode);
  };

  const handleJumpToSourceLine = (filePath: string, line: number) => {
    if (!filePath || line <= 0) return;
    setActiveFilePath(filePath);
    setHighlightedLine(line);
    setHighlightReason(`Ön İzleme İnceleyici -> ${filePath}:${line}`);
  };

  const handleRefreshFileTreeOnly = async () => {
    const root = activeDiskRootRef.current;
    if (!isTauriRuntime() || !root) return;
    try {
      const nextTree = await studioApi.readTree(root);
      if (activeDiskRootRef.current !== root) return;
      setProject((prev) => ({ ...prev, fileTree: nextTree }));
    } catch {
      // non-fatal tree refresh failure
    }
  };

  const handleLaunchExternalPreview = async (entryRelPath: string) => {
    if (!isTauriRuntime() || !project.diskRootPath) {
      appendLog('Build', 'warn', 'Harici tarayıcı ön izlemesi için proje disk klasörü açık olmalıdır.');
      return;
    }
    try {
      const res = await studioApi.launchWebPreview(project.diskRootPath, entryRelPath, true);
      appendLog(
        'Build',
        'success',
        `Harici tarayıcıda açıldı: ${res.url}${
          res.openedInBrowser ? '' : ` (${res.browserMessage})`
        }`
      );
    } catch (err) {
      appendLog('Build', 'error', `Harici ön izleme açılamadı: ${formatStudioError(err)}`);
    }
  };

  // Code-to-Visual Bi-directional Sync & Disk Save
  const handleCodeChangeAndSync = async (
    filePath: string,
    newContent: string
  ): Promise<boolean> => {
    const targetFile = project.files.find((f) => f.path === filePath);
    if (!targetFile) return false;

    const hasVisualAnnotations = shouldRunSchemaSyncOnSave(newContent);

    if (targetFile.isEntryUi && hasVisualAnnotations) {
      if (isTauriRuntime()) {
        const seq = ++codeSyncSeqRef.current;
        const rootAtCall = project.diskRootPath;
        try {
          const res = await studioApi.designerSyncCodeToDocument(
            filePath,
            newContent,
            project.document
          );
          if (codeSyncSeqRef.current !== seq || activeDiskRootRef.current !== rootAtCall) {
            return true;
          }
          const customToKeep = res.extractedCustomCode || project.customUserCode;
          const nextDoc = res.updatedDocument as VisualDocument;
          applyProjectDocumentUpdate(nextDoc, customToKeep);
          if (res.lineMappings && Object.keys(res.lineMappings).length > 0) {
            setProject((prev) => ({
              ...prev,
              lineMappings: { ...prev.lineMappings, ...res.lineMappings },
            }));
          }
          appendLog(
            'LSP',
            'success',
            `${filePath} Tree-sitter AST analizi tamamlandı: ${res.syncedCount} görsel özellik ön izlemeye yansıtıldı (Özel kod korundu).`
          );
        } catch {
          if (codeSyncSeqRef.current !== seq || activeDiskRootRef.current !== rootAtCall) {
            return true;
          }
          const { updatedDoc, extractedCustomCode, syncedCount } = parseCodeToDocument(
            newContent,
            project.document
          );
          applyProjectDocumentUpdate(updatedDoc, extractedCustomCode || project.customUserCode);
          appendLog(
            'LSP',
            'success',
            `${filePath} AST analizi tamamlandı: ${syncedCount} görsel özellik ön izlemeye yansıtıldı (Özel kod korundu).`
          );
        }
        return true;
      }
      const { updatedDoc, extractedCustomCode, syncedCount } = parseCodeToDocument(
        newContent,
        project.document
      );
      const customToKeep = extractedCustomCode || project.customUserCode;
      applyProjectDocumentUpdate(updatedDoc, customToKeep);
      appendLog(
        'LSP',
        'success',
        `${filePath} AST analizi tamamlandı: ${syncedCount} görsel özellik ön izlemeye yansıtıldı (Özel kod korundu).`
      );
      return true;
    }
    if (targetFile.isSchema) {
      try {
        const parsed = JSON.parse(newContent);
        if (parsed?.document?.nodes) {
          applyProjectDocumentUpdate(parsed.document as VisualDocument, project.customUserCode);
          appendLog('Designer', 'success', 'ui.schema.json güncellendi ve kaynak kod yeniden üretildi.');
          return true;
        }
        appendLog('LSP', 'error', 'ui.schema.json içinde geçerli "document.nodes" bulunamadı.');
        return false;
      } catch {
        appendLog('LSP', 'error', 'ui.schema.json geçersiz JSON formatında — lütfen sözdizimini kontrol edin.');
        return false;
      }
    }

    setProject((prev) => ({
      ...prev,
      files: prev.files.map((f) => (f.path === filePath ? { ...f, content: newContent } : f)),
    }));
    await persistFilesToDisk(project.diskRootPath, [{ path: filePath, content: newContent }]);
    if (targetFile.isEntryUi && isHtmlFilePath(filePath) && !hasVisualAnnotations) {
      appendLog(
        'BlazeCore',
        'info',
        `${filePath} serbest HTML olarak korundu ve kaydedildi (ui.schema.json üzerine yazılmadı).`
      );
    } else {
      appendLog('BlazeCore', 'info', `${filePath} kaydedildi${project.diskRootPath ? ' (Disk)' : ''}.`);
    }
    return true;
  };

  const handleSelectFile = async (path: string) => {
    setActiveFilePath(path);
    setHighlightedLine(null);
    if (project.diskRootPath && isTauriRuntime() && !project.files.some((f) => f.path === path)) {
      try {
        const res = await studioApi.readFile(project.diskRootPath, path);
        const lang = path.split('.').pop() || 'text';
        setProject((prev) => ({
          ...prev,
          files: [
            ...prev.files,
            {
              path,
              name: path.split('/').pop() || path,
              language: lang,
              content: res.content,
            },
          ],
        }));
      } catch (err) {
        appendLog('BlazeCore', 'error', `${path} okunamadı: ${String(err)}`);
      }
    }
  };

  const handleCreateEntry = async (relativePath: string, isDir: boolean) => {
    const clean = relativePath.replace(/^\/+/, '').trim();
    if (!clean) return;
    if (project.diskRootPath && isTauriRuntime()) {
      try {
        await studioApi.createEntry(project.diskRootPath, clean, isDir);
        const nextTree = await studioApi.readTree(project.diskRootPath);
        setProject((prev) => ({
          ...prev,
          fileTree: nextTree,
          files: isDir
            ? prev.files
            : [
                ...prev.files,
                {
                  path: clean,
                  name: clean.split('/').pop() || clean,
                  language: clean.split('.').pop() || 'text',
                  content: '',
                },
              ],
        }));
        if (!isDir) setActiveFilePath(clean);
        appendLog('BlazeCore', 'success', `Diskte oluşturuldu: ${clean}`);
      } catch (err) {
        appendLog('BlazeCore', 'error', `Oluşturma hatası: ${String(err)}`);
      }
      return;
    }

    if (!isDir) {
      setProject((prev) => {
        if (prev.files.some((f) => f.path === clean)) return prev;
        return {
          ...prev,
          files: [
            ...prev.files,
            {
              path: clean,
              name: clean.split('/').pop() || clean,
              language: clean.split('.').pop() || 'text',
              content: '',
            },
          ],
        };
      });
      setActiveFilePath(clean);
      appendLog('BlazeCore', 'info', `Dosya oluşturuldu: ${clean}`);
    }
  };

  const handleDeleteEntry = async (relativePath: string) => {
    const isDeletedPath = (p: string) => p === relativePath || p.startsWith(`${relativePath}/`);
    if (project.diskRootPath && isTauriRuntime()) {
      try {
        await studioApi.deleteEntry(project.diskRootPath, relativePath);
        const nextTree = await studioApi.readTree(project.diskRootPath);
        const remaining = project.files.filter((f) => !isDeletedPath(f.path));
        setProject((prev) => ({
          ...prev,
          fileTree: nextTree,
          files: remaining,
        }));
        if (isDeletedPath(activeFilePath) && remaining[0]) {
          setActiveFilePath(remaining[0].path);
        }
        appendLog('BlazeCore', 'warn', `Diskten silindi: ${relativePath}`);
      } catch (err) {
        appendLog('BlazeCore', 'error', `Silme hatası: ${String(err)}`);
      }
      return;
    }

    const remaining = project.files.filter(
      (f) => !isDeletedPath(f.path) || f.isEntryUi || f.isSchema
    );
    setProject((prev) => ({
      ...prev,
      files: remaining,
    }));
    if (isDeletedPath(activeFilePath) && remaining[0]) {
      setActiveFilePath(remaining[0].path);
    }
    appendLog('BlazeCore', 'warn', `Dosya kaldırıldı: ${relativePath}`);
  };

  // Undo & Redo Handlers
  const handleUndo = () => {
    if (undoStack.length === 0) return;
    const previous = undoStack[undoStack.length - 1];
    setRedoStack((prev) => [
      ...prev,
      { document: project.document, customUserCode: project.customUserCode },
    ]);
    setUndoStack((prev) => prev.slice(0, -1));
    applyProjectDocumentUpdate(previous.document, previous.customUserCode, false);
    appendLog('BlazeCore', 'info', 'İşlem geri alındı (Ortak Tasarım + Kod geçmişi).');
  };

  const handleRedo = () => {
    if (redoStack.length === 0) return;
    const next = redoStack[redoStack.length - 1];
    setUndoStack((prev) => [
      ...prev,
      { document: project.document, customUserCode: project.customUserCode },
    ]);
    setRedoStack((prev) => prev.slice(0, -1));
    applyProjectDocumentUpdate(next.document, next.customUserCode, false);
    appendLog('BlazeCore', 'info', 'İşlem yinelendi (Redo).');
  };

  // BlazeAI Local Prompt & Diff Approval Flow
  const activePersonaName =
    blazeCapabilities?.personas?.find((p) => p.id === aiPersonaId)?.name ||
    (aiPersonaId === 'stolas' ? 'Stolas' : aiPersonaId === 'koz' ? 'Köz' : 'Persephone');

  const handleCancelAiStream = () => {
    const reqId = activeStreamReqRef.current;
    if (reqId && isTauriRuntime()) {
      void studioApi.blazeaiCancelStream(reqId);
      appendLog('BlazeAI', 'warn', `${activePersonaName} akışı kullanıcı tarafından durduruldu.`);
    }
    setIsAiStreaming(false);
    activeStreamReqRef.current = null;
  };

  const handleSendAiPrompt = async (prompt: string) => {
    const personaLabel = activePersonaName;
    setAiMessages((prev) => [
      ...prev,
      { id: `u-${Date.now()}`, role: 'user', text: prompt },
    ]);

    if (isTauriRuntime()) {
      let rt = llmRuntimeStatus;
      try {
        rt = await studioApi.blazeaiProbeRuntimes();
        setLlmRuntimeStatus(rt);
      } catch {
        // keep previous status
      }

      const useLlamaCpp =
        Boolean(rt?.llamacppOnline) && (!rt?.ollamaOnline || aiModel.startsWith('llamacpp:'));
      const canStreamLive = Boolean(rt?.ollamaOnline || rt?.llamacppOnline);

      if (canStreamLive) {
        const reqId = `req-${Date.now()}`;
        activeStreamReqRef.current = reqId;
        setIsAiStreaming(true);
        setAiMessages((prev) => [
          ...prev,
          { id: `stream-${reqId}`, role: 'assistant', personaName: personaLabel, text: '' },
        ]);

        try {
          const activeFileObj = project.files.find((f) => f.path === activeFilePath);
          const selectedNode = project.document.nodes.find((n) => n.id === selectedNodeId);
          const res = await studioApi.blazeaiStreamChat({
            requestId: reqId,
            backend: useLlamaCpp ? 'llamaCpp' : 'ollama',
            model: aiModel.replace(/^llamacpp:/, ''),
            personaId: aiPersonaId,
            permissionLevel,
            history: aiMessages
              .filter((m) => !m.id.startsWith('ai-welcome') && m.text.trim().length > 0)
              .slice(-8)
              .map((m) => ({ role: m.role, content: m.text })),
            prompt,
            workspaceRoot: project.diskRootPath,
            workspaceContext: {
              projectName: project.name,
              framework: project.template.framework,
              activeFilePath,
              activeFileContent: activeFileObj?.content,
              openFiles: project.files.map((f) => f.path),
              selectedNodeSummary: selectedNode
                ? `${selectedNode.id} (${selectedNode.type}, text="${selectedNode.text}", x=${selectedNode.x}, y=${selectedNode.y})`
                : undefined,
            },
          });

          setAiMessages((prev) =>
            prev.map((m) =>
              m.id === `stream-${reqId}`
                ? { ...m, personaName: res.personaName, text: res.fullText || m.text }
                : m
            )
          );

          if (res.proposedEdits.length > 0) {
            const firstPlan = res.proposedEdits[0];
            if (permissionLevel >= 3 && project.diskRootPath) {
              const applied = await studioApi.blazeaiApplyEdit({
                workspaceRoot: project.diskRootPath,
                planToken: firstPlan.planToken,
                permissionLevel,
                userApproved: true,
                checkpointLabel: `BlazeAI (${res.personaName}) otomatik uygulama`,
              });
              setProject((prev) => ({
                ...prev,
                files: prev.files.map((f) =>
                  f.path === applied.targetFilePath
                    ? { ...f, content: firstPlan.proposedContent }
                    : f
                ),
              }));
              appendLog(
                'BlazeAI',
                'success',
                `${res.personaName} (${res.model}) değişikliği uyguladı · Checkpoint: ${applied.checkpointShortOid ?? 'yerel'}`
              );
            } else {
              setPendingPatch({
                id: firstPlan.planToken,
                planToken: firstPlan.planToken,
                personaId: res.personaId,
                prompt,
                summary: firstPlan.summary,
                targetFilePath: firstPlan.targetFilePath,
                modelName: `${res.personaName} · ${res.model}`,
                permissionLevel,
                proposedContent: firstPlan.proposedContent,
                diffLines: firstPlan.diffLines.map((d) => ({
                  type: d.kind,
                  oldLineNumber: d.oldLineNumber,
                  newLineNumber: d.newLineNumber,
                  content: d.content,
                })),
                createdAt: formatTime(),
              });
              appendLog(
                'BlazeAI',
                'info',
                `${res.personaName} (${res.model}) değişiklik önerisi hazırladı (${firstPlan.targetFilePath}) — Onayınız bekleniyor.`
              );
            }
          } else {
            appendLog('BlazeAI', 'info', `${res.personaName} (${res.model}) yanıtını tamamladı.`);
          }
          return;
        } catch (err) {
          setAiMessages((prev) =>
            prev.map((m) =>
              m.id === `stream-${reqId}`
                ? { ...m, text: `Bağlantı/Akış hatası: ${String(err)}` }
                : m
            )
          );
          appendLog('BlazeAI', 'error', `BlazeAI akış hatası: ${String(err)}`);
          return;
        } finally {
          setIsAiStreaming(false);
          activeStreamReqRef.current = null;
        }
      }
    }

    const result = buildBlazeAiResponse(prompt, project, `${personaLabel} · ${aiModel}`, permissionLevel);
    const offlinePrefix =
      isTauriRuntime() && !llmRuntimeStatus?.ollamaOnline && !llmRuntimeStatus?.llamacppOnline
        ? '[Yerel Ollama/llama.cpp çevrimdışı · Yerel AST Önerisi] '
        : '';
    setAiMessages((prev) => [
      ...prev,
      {
        id: `a-${Date.now() + 1}`,
        role: 'assistant',
        personaName: personaLabel,
        text: `${offlinePrefix}${result.replyText}`,
      },
    ]);

    if (result.pendingPatch) {
      let patchToSet = result.pendingPatch;
      if (isTauriRuntime() && project.diskRootPath) {
        try {
          const generated = generateProjectFiles(
            project.name,
            project.packageId,
            project.template,
            result.pendingPatch.proposedDocument!,
            project.customUserCode
          );
          const targetGen = generated.files.find((f) => f.path === result.pendingPatch!.targetFilePath);
          if (targetGen) {
            const rustPlan = await studioApi.blazeaiPlanEdit({
              workspaceRoot: project.diskRootPath,
              relativePath: targetGen.path,
              proposedContent: targetGen.content,
              summary: result.pendingPatch.summary,
              modelName: `${personaLabel} · ${aiModel}`,
              personaId: aiPersonaId,
            });
            patchToSet = {
              ...result.pendingPatch,
              planToken: rustPlan.planToken,
              personaId: aiPersonaId,
              proposedContent: rustPlan.proposedContent,
            };
          }
        } catch {
          // keep local preview patch if disk plan creation fails
        }
      }
      setPendingPatch(patchToSet);
      appendLog(
        'BlazeAI',
        'info',
        `${personaLabel} (${aiModel}) değişiklik önerisi hazırladı (${patchToSet.targetFilePath}) — Onayınız bekleniyor.`
      );
    } else if (result.autoAppliedDoc) {
      createCheckpoint(`BlazeAI Seviye ${permissionLevel} öncesi otomatik kayıt`);
      applyProjectDocumentUpdate(result.autoAppliedDoc, project.customUserCode);
      appendLog(
        'BlazeAI',
        'success',
        `${personaLabel} (${aiModel}) Seviye ${permissionLevel} kapsamında değişikliği uyguladı ve doğruladı.`
      );
    } else {
      appendLog('BlazeAI', 'info', `${personaLabel} (${aiModel}) Seviye ${permissionLevel} kapsamında yanıt üretti.`);
    }
  };

  const handleApprovePatch = async () => {
    if (!pendingPatch) return;
    if (pendingPatch.planToken && project.diskRootPath && isTauriRuntime()) {
      try {
        const applied = await studioApi.blazeaiApplyEdit({
          workspaceRoot: project.diskRootPath,
          planToken: pendingPatch.planToken,
          permissionLevel,
          userApproved: true,
          checkpointLabel: `BlazeAI onayı öncesi: "${pendingPatch.prompt.slice(0, 32)}"`,
        });
        if (pendingPatch.proposedDocument) {
          applyProjectDocumentUpdate(pendingPatch.proposedDocument, project.customUserCode);
        } else if (pendingPatch.proposedContent !== undefined) {
          setProject((prev) => ({
            ...prev,
            files: prev.files.map((f) =>
              f.path === applied.targetFilePath
                ? { ...f, content: pendingPatch.proposedContent! }
                : f
            ),
          }));
        }
        appendLog(
          'BlazeAI',
          'success',
          `Onaylanan Diff diske yazıldı (${applied.targetFilePath}) · Checkpoint: ${applied.checkpointShortOid ?? 'yerel'}`
        );
        setAiMessages((prev) => [
          ...prev,
          {
            id: `a-ok-${Date.now()}`,
            role: 'assistant',
            personaName: activePersonaName,
            text: `Değişiklik onaylandı, Git checkpoint (${applied.checkpointShortOid ?? 'hazır'}) alındı ve ${applied.targetFilePath} dosyasına güvenle işlendi.`,
          },
        ]);
        setPendingPatch(null);
        return;
      } catch (err) {
        appendLog('BlazeAI', 'error', `Diff uygulama hatası: ${String(err)}`);
        setAiMessages((prev) => [
          ...prev,
          {
            id: `a-err-${Date.now()}`,
            role: 'assistant',
            personaName: activePersonaName,
            text: `Değişiklik uygulanamadı: ${String(err)}`,
          },
        ]);
        return;
      }
    }

    createCheckpoint(`BlazeAI onayı öncesi: "${pendingPatch.prompt.slice(0, 32)}"`);
    if (pendingPatch.proposedDocument) {
      applyProjectDocumentUpdate(pendingPatch.proposedDocument, project.customUserCode);
    }
    appendLog(
      'BlazeAI',
      'success',
      `Onaylanan Diff uygulandı (${pendingPatch.targetFilePath}) — Görsel ön izleme ve kod güncellendi.`
    );
    setAiMessages((prev) => [
      ...prev,
      {
        id: `a-ok-${Date.now()}`,
        role: 'assistant',
        personaName: activePersonaName,
        text: `Değişiklik onaylandı ve ${pendingPatch.targetFilePath} dosyasına güvenle işlendi.`,
      },
    ]);
    setPendingPatch(null);
  };

  const handleRejectPatch = () => {
    if (!pendingPatch) return;
    if (pendingPatch.planToken && isTauriRuntime()) {
      void studioApi.blazeaiDiscardEdit(pendingPatch.planToken);
    }
    appendLog('BlazeAI', 'warn', `Önerilen değişiklik kullanıcı tarafından reddedildi.`);
    setPendingPatch(null);
  };

  // External File Open, Build, Test, Web Browser Launch & Smart Run Handlers
  const handleOpenExternalFile = async () => {
    if (!isTauriRuntime()) {
      appendLog('BlazeCore', 'warn', 'Dosya açma masaüstü (Tauri 2) çalışma zamanında aktif olur.');
      return;
    }
    try {
      const picked = await studioApi.pickFile();
      if (!picked) return;
      const ext = picked.fileName.split('.').pop()?.toLowerCase() || 'text';
      let virtualPath = picked.fileName;
      if (project.diskRootPath && picked.fullPath.startsWith(`${project.diskRootPath}/`)) {
        virtualPath = picked.fullPath.slice(project.diskRootPath.length + 1);
      }
      setProject((prev) => {
        const exists = prev.files.some((f) => f.path === virtualPath);
        const nextFiles = exists
          ? prev.files.map((f) => (f.path === virtualPath ? { ...f, content: picked.content } : f))
          : [
              ...prev.files,
              {
                path: virtualPath,
                name: picked.fileName,
                language: ext,
                content: picked.content,
              },
            ];
        return { ...prev, files: nextFiles };
      });
      setActiveFilePath(virtualPath);
      setScreen('ide');
      appendLog('BlazeCore', 'success', `Dosya açıldı: ${picked.fullPath}`);
    } catch (err) {
      appendLog('BlazeCore', 'error', `Dosya açma hatası: ${String(err)}`);
    }
  };

  const handleBuildProject = async () => {
    await flushLeftSave('save-all');
    const isRelease = buildProfile === 'Release';
    if (project.diskRootPath && isTauriRuntime()) {
      setShowBottomPanel(true);
      setRequestedBottomTab((p) => ({ tab: 'output', seq: (p?.seq ?? 0) + 1 }));
      appendLog(
        'Build',
        'info',
        `${project.name} (${project.template.framework} · ${buildProfile}) derleniyor...`
      );
      try {
        const res = await studioApi.toolchainRunTask(
          project.diskRootPath,
          project.template.framework,
          'build',
          `build-${Date.now()}`,
          isRelease
        );
        const summaryOut = res.outputLines.join(' ').trim();
        if (res.success) {
          appendLog(
            'Build',
            'success',
            `Derleme başarılı [${buildProfile}] (${res.commandDisplay} · ${res.durationMs}ms)${
              summaryOut ? `: ${summaryOut.slice(0, 180)}` : ''
            }`
          );
        } else {
          appendLog(
            'Build',
            'error',
            `Derleme hatası (çıkış=${res.exitCode}): ${summaryOut.slice(0, 240)}`
          );
        }
        return;
      } catch (err) {
        appendLog('Build', 'warn', `Araç zinciri uyarısı: ${String(err)}`);
        return;
      }
    }
    appendLog(
      'Build',
      'success',
      `Derleme başarılı [${buildProfile}]: ${project.name} (${project.template.framework}) · ${project.document.nodes.length} bileşen paketlendi.`
    );
  };

  const handleRunTests = async () => {
    await flushLeftSave('save-all');
    const isRelease = buildProfile === 'Release';
    if (project.diskRootPath && isTauriRuntime()) {
      setShowBottomPanel(true);
      setRequestedBottomTab((p) => ({ tab: 'output', seq: (p?.seq ?? 0) + 1 }));
      appendLog('Build', 'info', `${project.name} [${buildProfile}] test paketi çalıştırılıyor...`);
      try {
        const res = await studioApi.toolchainRunTask(
          project.diskRootPath,
          project.template.framework,
          'test',
          `test-${Date.now()}`,
          isRelease
        );
        const summaryOut = res.outputLines.join(' ').trim();
        appendLog(
          'Build',
          res.success ? 'success' : 'error',
          res.success
            ? `Testler geçti (${res.commandDisplay} · ${res.durationMs}ms)`
            : `Test hatası (çıkış=${res.exitCode}): ${summaryOut.slice(0, 240)}`
        );
        return;
      } catch (err) {
        appendLog('Build', 'warn', `Test çalıştırma uyarısı: ${String(err)}`);
        return;
      }
    }
    appendLog('Build', 'info', `Test kontrolü tamamlandı (${project.name}).`);
  };

  const handleRunInIdeLivePreview = () => {
    void flushLeftSave('save-active');
    setShowRightDesigner(true);
    setDesignerMode('live');
    appendLog(
      'Build',
      'success',
      `${project.name} IDE İçi Canlı Ön İzleme modunda başlatıldı — Sağdaki arayüzle doğrudan etkileşime geçebilirsiniz.`
    );
  };

  const handleOpenInSystemBrowser = async () => {
    await flushLeftSave('save-all');
    const lowerActive = activeFilePath.toLowerCase();
    const htmlCandidate =
      lowerActive.endsWith('.html') || lowerActive.endsWith('.htm')
        ? activeFilePath
        : project.files.find(
            (f) => f.path.toLowerCase().endsWith('.html') || f.path.toLowerCase().endsWith('.htm')
          )?.path;

    if (project.diskRootPath && isTauriRuntime()) {
      try {
        let entryToServe = htmlCandidate;
        if (!entryToServe) {
          const renderedHtml = await studioApi.designerRenderFrameworkPreview(
            project.document,
            project.template.framework
          );
          entryToServe = '.blaze/live-preview.html';
          await studioApi.writeFile(project.diskRootPath, entryToServe, renderedHtml);
        }
        const res = await studioApi.launchWebPreview(project.diskRootPath, entryToServe, true);
        appendLog(
          'Build',
          'success',
          `Yerel Web Sunucusu aktif: ${res.url}${
            res.openedInBrowser ? ' (Sistem web tarayıcısında açıldı)' : ''
          }`
        );
        return;
      } catch (err) {
        appendLog('Build', 'error', `Web ön izleme sunucusu hatası: ${String(err)}`);
        return;
      }
    }

    const activeFileObj = project.files.find((f) => f.path === (htmlCandidate || activeFilePath));
    if (activeFileObj && (lowerActive.endsWith('.html') || lowerActive.endsWith('.htm'))) {
      const blob = new Blob([activeFileObj.content], { type: 'text/html;charset=utf-8' });
      const blobUrl = URL.createObjectURL(blob);
      window.open(blobUrl, '_blank', 'noopener,noreferrer');
      appendLog('Build', 'success', `${activeFileObj.path} yeni tarayıcı sekmesinde açıldı.`);
      return;
    }
    handleRunInIdeLivePreview();
  };

  const posixSingleQuote = (val: string): string => `'${val.replace(/'/g, "'\\''")}'`;

  const handleRunActiveFileInTerminal = async () => {
    await flushLeftSave('save-active');
    setShowBottomPanel(true);
    setRequestedBottomTab((p) => ({ tab: 'terminal', seq: (p?.seq ?? 0) + 1 }));
    const ext = activeFilePath.split('.').pop()?.toLowerCase() || '';
    const quoted = posixSingleQuote(activeFilePath);
    const cargoFlag = buildProfile === 'Release' ? ' --release' : '';
    let cmd = `printf 'Aktif dosya: %s\\n' ${quoted}`;
    if (ext === 'py') cmd = `python3 ${quoted}`;
    else if (ext === 'js' || ext === 'mjs' || ext === 'cjs') cmd = `node ${quoted}`;
    else if (ext === 'ts' || ext === 'tsx') cmd = `npx tsx ${quoted}`;
    else if (ext === 'rs') cmd = `cargo run${cargoFlag}`;
    else if (ext === 'c')
      cmd = `mkdir -p .blaze/bin && gcc ${quoted} -o .blaze/bin/c_run && ./.blaze/bin/c_run`;
    else if (ext === 'cpp' || ext === 'cc' || ext === 'cxx')
      cmd = `mkdir -p .blaze/bin && g++ ${quoted} -o .blaze/bin/cpp_run && ./.blaze/bin/cpp_run`;
    else if (ext === 'cs')
      cmd = buildProfile === 'Release' ? 'dotnet run -c Release' : 'dotnet run';
    else if (ext === 'sh') cmd = `bash ${quoted}`;
    else if (ext === 'html' || ext === 'htm') {
      await handleOpenInSystemBrowser();
      return;
    }
    dispatchTerminalCmd({ type: 'run-text', text: cmd });
    appendLog('Build', 'info', `PTY Terminalde çalıştırılıyor: ${cmd}`);
  };

  const handleSmartRunProject = () => {
    const ext = activeFilePath.split('.').pop()?.toLowerCase() || '';
    if (ext === 'html' || ext === 'htm' || project.template.framework === 'html-css-ts') {
      setDesignerMode('live');
      void handleOpenInSystemBrowser();
      return;
    }
    if (
      ['py', 'c', 'cpp', 'cc', 'sh', 'js', 'mjs'].includes(ext) &&
      project.document.nodes.length === 0
    ) {
      void handleRunActiveFileInTerminal();
      return;
    }
    handleRunInIdeLivePreview();
  };

  const handleExecutePluginCommand = (commandId: string, pluginName: string) => {
    const quoted = posixSingleQuote(activeFilePath);
    switch (commandId) {
      case 'python.runActiveFile':
        void (async () => {
          await flushLeftSave('save-active');
          setShowBottomPanel(true);
          setRequestedBottomTab((p) => ({ tab: 'terminal', seq: (p?.seq ?? 0) + 1 }));
          dispatchTerminalCmd({ type: 'run-text', text: `python3 ${quoted}` });
          appendLog('Build', 'info', `[Eklenti: ${pluginName}] python3 ${activeFilePath} çalıştırılıyor.`);
        })();
        break;
      case 'python.pytest':
        setShowBottomPanel(true);
        setRequestedBottomTab((p) => ({ tab: 'terminal', seq: (p?.seq ?? 0) + 1 }));
        dispatchTerminalCmd({ type: 'run-text', text: 'pytest -q' });
        appendLog('Build', 'info', `[Eklenti: ${pluginName}] pytest çalıştırılıyor.`);
        break;
      case 'cpp.compileAndDebug':
        void (async () => {
          await flushLeftSave('save-active');
          setShowBottomPanel(true);
          setRequestedBottomTab((p) => ({ tab: 'terminal', seq: (p?.seq ?? 0) + 1 }));
          const compiler = activeFilePath.endsWith('.c') ? 'gcc' : 'g++';
          dispatchTerminalCmd({
            type: 'run-text',
            text: `mkdir -p .blaze/bin && ${compiler} -g ${quoted} -o .blaze/bin/debug_app && echo "Hata ayıklama ikilisi hazır: .blaze/bin/debug_app"`,
          });
          appendLog('Build', 'info', `[Eklenti: ${pluginName}] ${compiler} -g ile hata ayıklama derlemesi başlatıldı.`);
        })();
        break;
      case 'web.openInBrowser':
        void handleOpenInSystemBrowser();
        break;
      case 'rust.cargoCheck':
        setShowBottomPanel(true);
        setRequestedBottomTab((p) => ({ tab: 'terminal', seq: (p?.seq ?? 0) + 1 }));
        dispatchTerminalCmd({ type: 'run-text', text: 'cargo check' });
        appendLog('Build', 'info', `[Eklenti: ${pluginName}] cargo check başlatıldı.`);
        break;
      case 'rust.cargoTest':
        setShowBottomPanel(true);
        setRequestedBottomTab((p) => ({ tab: 'terminal', seq: (p?.seq ?? 0) + 1 }));
        dispatchTerminalCmd({ type: 'run-text', text: 'cargo test' });
        appendLog('Build', 'info', `[Eklenti: ${pluginName}] cargo test başlatıldı.`);
        break;
      case 'theme.switch': {
        const order: IdeThemeId[] = [
          'blaze-dark',
          'vscode-dark',
          'android-darcula',
          'midnight-obsidian',
        ];
        const nextTheme = order[(order.indexOf(activeTheme) + 1) % order.length];
        setActiveTheme(nextTheme);
        appendLog('BlazeCore', 'success', `[Eklenti: ${pluginName}] Tema değiştirildi: ${nextTheme}`);
        break;
      }
      default:
        appendLog('BlazeCore', 'info', `[Eklenti: ${pluginName}] Komut tetiklendi: ${commandId}`);
    }
  };

  const pluginPaletteCommands: PaletteCommand[] = useMemo(() => {
    const out: PaletteCommand[] = [];
    for (const pl of installedPlugins) {
      if (!pl.enabled) continue;
      for (const cmdId of pl.manifest.contributedCommands) {
        out.push({
          id: `plugin-${pl.manifest.id}-${cmdId}`,
          category: `Eklenti: ${pl.manifest.name}`,
          label: cmdId,
          action: () => handleExecutePluginCommand(cmdId, pl.manifest.name),
        });
      }
    }
    return out;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [installedPlugins, activeFilePath, activeTheme, project.diskRootPath]);

  const handleQuitApp = () => {
    if (isTauriRuntime()) {
      void studioApi.quitApp();
    } else {
      window.close();
    }
  };

  globalShortcutHandlersRef.current = {
    smartRun: handleSmartRunProject,
    openBrowser: () => void handleOpenInSystemBrowser(),
    build: () => void handleBuildProject(),
    openExternalFile: () => void handleOpenExternalFile(),
    quit: handleQuitApp,
  };

  const handleTriggerLiveEvent = (
    node: VisualNode,
    eventType: 'click' | 'change',
    detail?: string
  ) => {
    const fnName = eventType === 'click' ? node.events.click : node.events.change;
    appendLog(
      'BlazeCore',
      'success',
      `[Canlı Çalıştırma] ${node.id} (${eventType}) -> ${fnName || 'varsayılan işleyici'}() çalıştı${
        detail !== undefined ? ` · değer="${detail}"` : ''
      }`
    );
  };

  return (
    <>
      {screen === 'welcome' ? (
        <WelcomeAndInstaller
          workloads={workloads}
          onToggleWorkload={handleToggleWorkload}
          onToggleDependency={handleToggleDependency}
          onInstallMissing={handleInstallMissing}
          isInstalling={isInstalling}
          installProgress={installProgress}
          installStatusText={installStatusText}
          onOpenWizard={(tpl) => {
            setWizardInitialTemplate(tpl);
            setWizardOpen(true);
          }}
          onQuickOpenProject={(tpl, name) => void launchProject(tpl, name, undefined, undefined, 2, true)}
          onOpenDiskProject={handleOpenDiskProject}
          recentDiskProjects={recentDiskProjects}
          hasActiveProject={hasOpenedIdeOnce}
          onReturnToIde={() => setScreen('ide')}
          onOpenSettings={() => setSettingsOpen(true)}
        />
      ) : (
        <div
          ref={ideShellRef}
          className="h-screen w-screen overflow-hidden flex flex-col bg-[#181818] text-[#CCCCCC]"
        >
          <IdeTopToolbar
            project={project}
            activeFilePath={activeFilePath}
            recentProjects={recentDiskProjects}
            canUndo={undoStack.length > 0}
            canRedo={redoStack.length > 0}
            autoSave={autoSave}
            wordWrap={wordWrap}
            showMinimap={showMinimap}
            showRightDesigner={showRightDesigner}
            showBottomPanel={showBottomPanel}
            designerMode={designerMode}
            activeTheme={activeTheme}
            buildProfile={buildProfile}
            onChangeBuildProfile={setBuildProfile}
            onToggleAutoSave={() => setAutoSave((v) => !v)}
            onToggleWordWrap={() => setWordWrap((v) => !v)}
            onToggleMinimap={() => setShowMinimap((v) => !v)}
            onToggleRightDesigner={() => setShowRightDesigner((v) => !v)}
            onToggleBottomPanel={() => setShowBottomPanel((v) => !v)}
            onAdjustFontSize={(delta) =>
              setPreferences((p) => ({
                ...p,
                editorFontSize: Math.max(10, Math.min(28, p.editorFontSize + delta)),
              }))
            }
            onChangeTheme={setActiveTheme}
            onChangeDesignerMode={handleUserChangeDesignerMode}
            onUndo={handleUndo}
            onRedo={handleRedo}
            onSaveActiveFile={() => dispatchLeftCmd({ type: 'save-active' })}
            onSaveFileAs={() => dispatchLeftCmd({ type: 'save-as' })}
            onSaveAllFiles={() => dispatchLeftCmd({ type: 'save-all' })}
            onRevertFile={() => dispatchLeftCmd({ type: 'revert-file' })}
            onCloseActiveEditor={() => dispatchLeftCmd({ type: 'close-active-tab' })}
            onNewFile={() => dispatchLeftCmd({ type: 'new-file' })}
            onOpenExternalFile={() => void handleOpenExternalFile()}
            onOpenRecentProject={(rootPath) => void handleOpenDiskProject(rootPath)}
            onSaveCheckpoint={() => createCheckpoint('Manuel geliştirici kontrol noktası')}
            onBuildProject={() => void handleBuildProject()}
            onRunTests={() => void handleRunTests()}
            onSmartRunProject={handleSmartRunProject}
            onOpenInSystemBrowser={() => void handleOpenInSystemBrowser()}
            onRunInIdeLivePreview={handleRunInIdeLivePreview}
            onRunActiveFileInTerminal={() => void handleRunActiveFileInTerminal()}
            onNewTerminalSession={() => {
              setShowBottomPanel(true);
              setRequestedBottomTab((prev) => ({ tab: 'terminal', seq: (prev?.seq ?? 0) + 1 }));
              dispatchTerminalCmd({ type: 'new-session' });
            }}
            onTriggerEditorAction={(action) => dispatchEditorCmd(action)}
            onOpenLeftSidebar={(tab, replaceMode) =>
              dispatchLeftCmd({ type: 'open-sidebar', tab, replaceMode })
            }
            onToggleLeftSidebar={() => dispatchLeftCmd({ type: 'toggle-sidebar' })}
            onToggleSymbolOutline={() => dispatchLeftCmd({ type: 'toggle-outline' })}
            onOpenNewProjectWizard={() => setWizardOpen(true)}
            onOpenFolder={() => void handleOpenDiskProject()}
            onOpenWelcomeWorkloads={() => setScreen('welcome')}
            onOpenSettings={() => setSettingsOpen(true)}
            onOpenCommandPalette={(mode) => {
              setPaletteMode(mode);
              setPaletteOpen(true);
            }}
            onSelectBottomTab={(tab) => {
              setShowBottomPanel(true);
              setRequestedBottomTab((prev) => ({ tab, seq: (prev?.seq ?? 0) + 1 }));
            }}
            onClearNodeSelection={() => setSelectedNodeId(null)}
            onQuitApp={handleQuitApp}
          />

          {/* Main Resizable Split Workspace: Left (Project Architecture & Code) | Sash | Right (Visual Designer + Toolbox/Properties) */}
          <main
            ref={upperWorkspaceRef}
            className="flex-1 flex min-h-0 overflow-hidden relative"
          >
            <div
              style={{ width: showRightDesigner ? `${panelLayout.leftWorkspacePercent}%` : '100%' }}
              className="h-full min-h-0 min-w-0 shrink-0 overflow-hidden border-r border-[#2B2D30]"
            >
              <LeftCodePane
                project={project}
                activeFilePath={activeFilePath}
                onSelectFile={handleSelectFile}
                highlightedLine={highlightedLine}
                highlightReason={highlightReason}
                selectedNodeId={selectedNodeId}
                onSelectNode={(id) => setSelectedNodeId(id)}
                onJumpToNodeCode={handleDoubleClickWidget}
                onCodeChangeAndSync={handleCodeChangeAndSync}
                onCreateEntry={handleCreateEntry}
                onDeleteEntry={handleDeleteEntry}
                checkpoints={checkpoints}
                onDiskRestored={(r) => {
                  if (project.diskRootPath) void handleOpenDiskProject(project.diskRootPath);
                  appendLog('BlazeCore', 'warn', `Checkpoint geri yüklendi (${r.applied} değişiklik, önceki durum: ${r.preRestoreId})`);
                }}
                onDiskReload={() => {
                  if (project.diskRootPath) void handleOpenDiskProject(project.diskRootPath);
                }}
                onRefreshFileTree={() => {
                  void handleRefreshFileTreeOnly();
                }}
                onGitLog={(l, m) => appendLog('BlazeCore', l, m)}
                onOpenWorkloads={() => setScreen('welcome')}
                onOpenSettings={() => setSettingsOpen(true)}
                explorerWidth={panelLayout.explorerWidth}
                onResizeExplorer={(nextW) => updateLayout({ explorerWidth: nextW })}
                editorFontSize={preferences.editorFontSize}
                monoFontFamily={resolveMonoFontStack(preferences.monoFont)}
                autoSave={autoSave}
                wordWrap={wordWrap}
                showMinimap={showMinimap}
                onPluginsChanged={reloadInstalledPlugins}
                onExecutePluginCommand={handleExecutePluginCommand}
                onDraftsChanged={setLiveDraftBuffers}
              />
            </div>

            {showRightDesigner && (
              <>
                {/* Main Vertical Resize Sash between Code Panel and Visual Designer */}
                <div
                  role="separator"
                  aria-orientation="vertical"
                  aria-label="Kod paneli ve görsel tasarımcı genişliğini boyutlandır"
                  data-active={resizingMainVertical}
                  onPointerDown={(e) => {
                    e.preventDefault();
                    e.currentTarget.setPointerCapture(e.pointerId);
                    setResizingMainVertical(true);
                  }}
                  onPointerMove={(e) => {
                    if (!resizingMainVertical || !upperWorkspaceRef.current) return;
                    const rect = upperWorkspaceRef.current.getBoundingClientRect();
                    if (rect.width <= 0) return;
                    const pct = ((e.clientX - rect.left) / rect.width) * 100;
                    updateLayout({ leftWorkspacePercent: pct });
                  }}
                  onPointerUp={(e) => {
                    if (!resizingMainVertical) return;
                    e.currentTarget.releasePointerCapture(e.pointerId);
                    setResizingMainVertical(false);
                  }}
                  className="ide-sash-v -ml-[2px] -mr-[2px]"
                />

                <div className="flex-1 h-full min-h-0 min-w-0 overflow-hidden">
                  <RightDesignerPane
                    project={project}
                    selectedNodeId={selectedNodeId}
                    onSelectNode={setSelectedNodeId}
                    onDoubleClickNode={handleDoubleClickWidget}
                    onAddWidget={handleAddWidget}
                    onUpdateNode={handleUpdateNode}
                    onUpdateCanvasMeta={handleUpdateCanvasMeta}
                    onDeleteNode={handleDeleteNode}
                    onTriggerLiveEvent={handleTriggerLiveEvent}
                    designerMode={designerMode}
                    onChangeDesignerMode={handleUserChangeDesignerMode}
                    activeFilePath={activeFilePath}
                    liveDraftBuffers={liveDraftBuffers}
                    previewSyncRevision={previewSyncRevision}
                    onJumpToSourceLine={handleJumpToSourceLine}
                    onLaunchExternalPreview={handleLaunchExternalPreview}
                    rightDockWidth={panelLayout.rightDockWidth}
                    onResizeRightDock={(nextW) => updateLayout({ rightDockWidth: nextW })}
                    toolboxHeightPercent={panelLayout.toolboxHeightPercent}
                    onResizeToolboxHeight={(nextPct) => updateLayout({ toolboxHeightPercent: nextPct })}
                    snapToGrid={preferences.snapToGrid}
                  />
                </div>
              </>
            )}
          </main>

          {/* Horizontal Resize Sash between Upper Workspace and Bottom Panels (+ 2D Corner Handle for Code Panel) */}
          <div style={{ display: showBottomPanel ? 'block' : 'none' }}>
            <div
              role="separator"
              aria-orientation="horizontal"
              aria-label="Çalışma alanı ve alt panel yüksekliğini boyutlandır"
              data-active={resizingBottomHorizontal}
              onPointerDown={(e) => {
                e.preventDefault();
                e.currentTarget.setPointerCapture(e.pointerId);
                setResizingBottomHorizontal(true);
              }}
              onPointerMove={(e) => {
                if (!resizingBottomHorizontal || !ideShellRef.current) return;
                const rect = ideShellRef.current.getBoundingClientRect();
                const nextHeight = rect.bottom - e.clientY;
                updateLayout({ bottomPanelHeight: nextHeight });
              }}
              onPointerUp={(e) => {
                if (!resizingBottomHorizontal) return;
                e.currentTarget.releasePointerCapture(e.pointerId);
                setResizingBottomHorizontal(false);
              }}
              className="ide-sash-h -mt-[2px] -mb-[2px] relative"
            >
              {/* 2D Corner Intersection Handle: Resize Code Panel Width & Height Simultaneously */}
              {showRightDesigner && (
                <div
                  aria-label="Kod panelini köşeden boyutlandır"
                  title="Kod panelini köşeden hem yatay hem dikey boyutlandır"
                  style={{ left: `calc(${panelLayout.leftWorkspacePercent}% - 6px)` }}
                  onPointerDown={(e) => {
                    e.stopPropagation();
                    e.preventDefault();
                    e.currentTarget.setPointerCapture(e.pointerId);
                    setResizingCenterCorner(true);
                  }}
                  onPointerMove={(e) => {
                    if (!resizingCenterCorner || !ideShellRef.current || !upperWorkspaceRef.current)
                      return;
                    const shellRect = ideShellRef.current.getBoundingClientRect();
                    const upperRect = upperWorkspaceRef.current.getBoundingClientRect();
                    if (upperRect.width > 0) {
                      const pct = ((e.clientX - upperRect.left) / upperRect.width) * 100;
                      updateLayout({
                        leftWorkspacePercent: pct,
                        bottomPanelHeight: shellRect.bottom - e.clientY,
                      });
                    }
                  }}
                  onPointerUp={(e) => {
                    if (!resizingCenterCorner) return;
                    e.currentTarget.releasePointerCapture(e.pointerId);
                    setResizingCenterCorner(false);
                  }}
                  className="w-3.5 h-3.5 -top-1.5 absolute cursor-nwse-resize z-40"
                />
              )}
            </div>

            {/* Bottom Dock: Output / Terminal on Bottom-Left | Sash | BlazeAI Local Assistant on Bottom-Right */}
            <BottomPanels
              project={project}
              logs={logs}
              onClearLogs={() => setLogs([])}
              aiModel={aiModel}
              onChangeAiModel={setAiModel}
              aiPersonaId={aiPersonaId}
              onChangeAiPersonaId={setAiPersonaId}
              llmRuntimeStatus={llmRuntimeStatus}
              isAiStreaming={isAiStreaming}
              onCancelAiStream={handleCancelAiStream}
              blazeCapabilities={blazeCapabilities}
              permissionLevel={permissionLevel}
              onChangePermissionLevel={setPermissionLevel}
              aiMessages={aiMessages}
              pendingPatch={pendingPatch}
              onSendAiPrompt={handleSendAiPrompt}
              onApprovePatch={handleApprovePatch}
              onRejectPatch={handleRejectPatch}
              height={panelLayout.bottomPanelHeight}
              leftPercent={panelLayout.bottomLeftPercent}
              onResizeLeftPercent={(nextPct) => updateLayout({ bottomLeftPercent: nextPct })}
              requestedLeftTab={requestedBottomTab}
            />
          </div>
        </div>
      )}

      <CommandPaletteModal
        isOpen={paletteOpen}
        initialMode={paletteMode}
        workspaceRoot={project.diskRootPath}
        activeFile={project.files.find((f) => f.path === activeFilePath)}
        files={project.files}
        onSelectFile={handleSelectFile}
        onJumpToLine={(ln) => dispatchEditorCmd('gotoLineNum', ln)}
        onClose={() => setPaletteOpen(false)}
        commands={
          [
            {
              id: 'new-file',
              category: 'Dosya',
              label: 'Yeni Dosya Oluştur',
              shortcut: 'Ctrl+N',
              action: () => dispatchLeftCmd({ type: 'new-file' }),
            },
            {
              id: 'new-project',
              category: 'Dosya',
              label: 'Yeni Proje Oluştur',
              shortcut: 'Ctrl+Shift+N',
              action: () => setWizardOpen(true),
            },
            {
              id: 'open-file',
              category: 'Dosya',
              label: 'Dosya Aç...',
              shortcut: 'Ctrl+O',
              action: () => void handleOpenExternalFile(),
            },
            {
              id: 'open-folder',
              category: 'Dosya',
              label: 'Diskten Klasör Aç...',
              shortcut: 'Ctrl+K Ctrl+O',
              action: () => void handleOpenDiskProject(),
            },
            {
              id: 'save-active',
              category: 'Dosya',
              label: 'Aktif Dosyayı Kaydet',
              shortcut: 'Ctrl+S',
              action: () => dispatchLeftCmd({ type: 'save-active' }),
            },
            {
              id: 'save-as',
              category: 'Dosya',
              label: 'Farklı Kaydet... (Save As)',
              shortcut: 'Ctrl+Shift+S',
              action: () => dispatchLeftCmd({ type: 'save-as' }),
            },
            {
              id: 'save-all',
              category: 'Dosya',
              label: 'Tüm Dosyaları Kaydet',
              action: () => dispatchLeftCmd({ type: 'save-all' }),
            },
            {
              id: 'save-cp',
              category: 'Git',
              label: 'Kaydetme Noktası (Git Checkpoint) Oluştur',
              action: () => createCheckpoint('Komut paleti kontrol noktası'),
            },
            {
              id: 'search-files',
              category: 'Düzenle',
              label: 'Dosyalarda Ara (Find in Files)',
              shortcut: 'Ctrl+Shift+F',
              action: () => dispatchLeftCmd({ type: 'open-sidebar', tab: 'search', replaceMode: false }),
            },
            {
              id: 'replace-files',
              category: 'Düzenle',
              label: 'Dosyalarda Değiştir (Replace in Files)',
              shortcut: 'Ctrl+Shift+H',
              action: () => dispatchLeftCmd({ type: 'open-sidebar', tab: 'search', replaceMode: true }),
            },
            {
              id: 'extensions',
              category: 'Görünüm',
              label: 'Eklentiler & Paket Pazarı (Extensions)',
              shortcut: 'Ctrl+Shift+X',
              action: () => dispatchLeftCmd({ type: 'open-sidebar', tab: 'extensions' }),
            },
            {
              id: 'build',
              category: 'Çalıştır',
              label: 'Projeyi Derle',
              shortcut: 'Ctrl+Shift+B',
              action: () => void handleBuildProject(),
            },
            {
              id: 'run',
              category: 'Çalıştır',
              label: 'Akıllı Çalıştır (Web Tarayıcı / Canlı Ön İzleme / Terminal)',
              shortcut: 'F5',
              action: handleSmartRunProject,
            },
            {
              id: 'run-browser',
              category: 'Çalıştır',
              label: 'Sistem Web Tarayıcısında Aç (Canlı HTTP Sunucusu)',
              action: () => void handleOpenInSystemBrowser(),
            },
            {
              id: 'run-terminal',
              category: 'Çalıştır',
              label: 'Aktif Dosyayı PTY Terminalde Çalıştır',
              action: () => void handleRunActiveFileInTerminal(),
            },
            {
              id: 'tab-terminal',
              category: 'Görünüm',
              label: 'Terminal Panelini Aç',
              shortcut: 'Ctrl+`',
              action: () => {
                setShowBottomPanel(true);
                setRequestedBottomTab((p) => ({ tab: 'terminal', seq: (p?.seq ?? 0) + 1 }));
              },
            },
            {
              id: 'tab-tools',
              category: 'Görünüm',
              label: 'Araç Zinciri, GDB Hata Ayıklama ve Eklentiler',
              action: () => {
                setShowBottomPanel(true);
                setRequestedBottomTab((p) => ({ tab: 'tools', seq: (p?.seq ?? 0) + 1 }));
              },
            },
            {
              id: 'toggle-designer',
              category: 'Görünüm',
              label: 'Görsel Tasarımcı Panelini Göster/Gizle',
              action: () => setShowRightDesigner((v) => !v),
            },
            {
              id: 'toggle-wordwrap',
              category: 'Görünüm',
              label: 'Sözcük Kaydırma (Word Wrap) Aç/Kapat',
              shortcut: 'Alt+Z',
              action: () => setWordWrap((v) => !v),
            },
            {
              id: 'mode-design',
              category: 'Tasarımcı',
              label: 'Tasarım Moduna Geç',
              action: () => setDesignerMode('design'),
            },
            {
              id: 'mode-blueprint',
              category: 'Tasarımcı',
              label: 'Blueprint Moduna Geç',
              action: () => setDesignerMode('blueprint'),
            },
            {
              id: 'mode-live',
              category: 'Tasarımcı',
              label: 'Canlı Ön İzleme Moduna Geç',
              action: () => setDesignerMode('live'),
            },
            {
              id: 'theme-blaze',
              category: 'Tema',
              label: 'Blaze Dark',
              action: () => setActiveTheme('blaze-dark'),
            },
            {
              id: 'theme-vscode',
              category: 'Tema',
              label: 'VS Code Dark+',
              action: () => setActiveTheme('vscode-dark'),
            },
            {
              id: 'theme-darcula',
              category: 'Tema',
              label: 'Android Darcula',
              action: () => setActiveTheme('android-darcula'),
            },
            {
              id: 'theme-obsidian',
              category: 'Tema',
              label: 'Midnight Obsidian',
              action: () => setActiveTheme('midnight-obsidian'),
            },
            {
              id: 'settings',
              category: 'Tercihler',
              label: 'IDE Ayarlarını Aç',
              shortcut: 'Ctrl+,',
              action: () => setSettingsOpen(true),
            },
            {
              id: 'welcome',
              category: 'Yardım',
              label: 'Hoş Geldiniz & Diller/SDK Ekranı',
              action: () => setScreen('welcome'),
            },
            ...pluginPaletteCommands,
          ] as PaletteCommand[]
        }
      />

      <ProjectWizardModal
        isOpen={wizardOpen}
        onClose={() => setWizardOpen(false)}
        workloads={workloads}
        onInstallWorkloadSdk={(wlId) => handleInstallMissing([wlId])}
        isInstalling={isInstalling}
        initialTemplate={wizardInitialTemplate}
        defaultLocationDir={defaultProjectsDir}
        onPickFolder={isTauriRuntime() ? studioApi.pickFolder : undefined}
        onCreateProject={({
          template,
          projectName,
          location,
          packageId,
          initialPermissionLevel,
        }) =>
          launchProject(template, projectName, location, packageId, initialPermissionLevel)
        }
      />

      <SettingsModal
        isOpen={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        preferences={preferences}
        onUpdatePreferences={(next) => setPreferences((prev) => ({ ...prev, ...next }))}
        onResetLayout={() => setPanelLayout(DEFAULT_PANEL_LAYOUT)}
      />
    </>
  );
}
