import React, { useEffect, useMemo, useRef, useState } from 'react';
import { isTauriRuntime, studioApi } from '../engine/tauriBridge';
import { isFreeformHtmlDocument, isHtmlFilePath } from '../engine/livePreviewHelpers';
import {
  ArrowDownAZ,
  CheckSquare,
  ChevronDown,
  ChevronRight,
  ChevronUp,
  Code2,
  Crosshair,
  ExternalLink,
  Grid,
  Heading1,
  Laptop,
  List,
  ListTree,
  Monitor,
  MousePointer,
  Play,
  Plus,
  RectangleHorizontal,
  RefreshCw,
  Search,
  SlidersHorizontal,
  Smartphone,
  Square,
  Table2,
  Tablet,
  Terminal,
  TextCursorInput,
  Trash2,
  Type,
  Zap,
} from 'lucide-react';
import { ActiveProject, VisualDocument, VisualNode, WidgetType } from '../types/ide';

interface RightDesignerPaneProps {
  project: ActiveProject;
  selectedNodeId: string | null;
  onSelectNode: (nodeId: string | null) => void;
  onDoubleClickNode: (nodeId: string) => void;
  onAddWidget: (type: WidgetType, dropX?: number, dropY?: number) => void;
  onUpdateNode: (nodeId: string, updater: (prev: VisualNode) => VisualNode) => void;
  onUpdateCanvasMeta: (updater: (prev: VisualDocument) => VisualDocument) => void;
  onDeleteNode: (nodeId: string) => void;
  onTriggerLiveEvent: (node: VisualNode, eventType: 'click' | 'change', detail?: string) => void;
  designerMode: 'design' | 'blueprint' | 'live';
  onChangeDesignerMode: (mode: 'design' | 'blueprint' | 'live') => void;
  activeFilePath?: string;
  liveDraftBuffers?: Record<string, string>;
  previewSyncRevision?: number;
  onJumpToSourceLine?: (filePath: string, line: number) => void;
  onLaunchExternalPreview?: (entryRelPath: string) => void;
  rightDockWidth: number;
  onResizeRightDock: (nextWidth: number) => void;
  toolboxHeightPercent: number;
  onResizeToolboxHeight: (nextPercent: number) => void;
  snapToGrid: boolean;
}

interface CompactToolboxDef {
  type: WidgetType;
  name: string;
  category: 'common' | 'inputs' | 'containers';
  icon: React.ComponentType<{ className?: string }>;
  hint: string;
}

const COMPACT_TOOLBOX: CompactToolboxDef[] = [
  {
    type: 'Button',
    name: 'Button',
    category: 'common',
    icon: RectangleHorizontal,
    hint: 'Tıklanabilir aksiyon butonu (onClick / clicked)',
  },
  {
    type: 'Label',
    name: 'Label',
    category: 'common',
    icon: Type,
    hint: 'Açıklama ve metin etiketi',
  },
  {
    type: 'Heading',
    name: 'Heading',
    category: 'common',
    icon: Heading1,
    hint: 'Bölüm veya pencere başlığı',
  },
  {
    type: 'TextInput',
    name: 'TextBox / Entry',
    category: 'inputs',
    icon: TextCursorInput,
    hint: 'Tek satır metin giriş alanı',
  },
  {
    type: 'CheckBox',
    name: 'CheckBox',
    category: 'inputs',
    icon: CheckSquare,
    hint: 'İkili onay kutusu (Checked)',
  },
  {
    type: 'Slider',
    name: 'TrackBar / Slider',
    category: 'inputs',
    icon: SlidersHorizontal,
    hint: 'Sayısal değer kaydırıcısı (0-100)',
  },
  {
    type: 'Select',
    name: 'ComboBox',
    category: 'inputs',
    icon: List,
    hint: 'Açılır seçim kutusu',
  },
  {
    type: 'Card',
    name: 'Panel / GroupBox',
    category: 'containers',
    icon: Square,
    hint: 'Çerçeveli gruplama kutusu',
  },
  {
    type: 'ListView',
    name: 'ListView',
    category: 'containers',
    icon: Table2,
    hint: 'Satırlı veri listesi görünümü',
  },
];

const TOOLBOX_CATEGORIES: Array<{ id: 'common' | 'inputs' | 'containers'; label: string }> = [
  { id: 'common', label: 'Temel Kontroller' },
  { id: 'inputs', label: 'Giriş & Form' },
  { id: 'containers', label: 'Kapsayıcılar & Veri' },
];

interface PropertyRowSpec {
  key: string;
  label: string;
  category: 'Tasarım' | 'Görünüm' | 'Yerleşim' | 'Davranış';
  description: string;
  renderValue: () => React.ReactNode;
}

function normalizeHexForPicker(color: string, fallback = '#2b5b84'): string {
  const trimmed = color.trim();
  if (/^#[0-9a-fA-F]{6}$/.test(trimmed)) return trimmed;
  if (/^#[0-9a-fA-F]{3}$/.test(trimmed)) {
    const r = trimmed[1];
    const g = trimmed[2];
    const b = trimmed[3];
    return `#${r}${r}${g}${g}${b}${b}`;
  }
  return fallback;
}

export const RightDesignerPane: React.FC<RightDesignerPaneProps> = ({
  project,
  selectedNodeId,
  onSelectNode,
  onDoubleClickNode,
  onAddWidget,
  onUpdateNode,
  onUpdateCanvasMeta,
  onDeleteNode,
  onTriggerLiveEvent,
  designerMode,
  onChangeDesignerMode,
  activeFilePath,
  liveDraftBuffers,
  previewSyncRevision = 0,
  onJumpToSourceLine,
  onLaunchExternalPreview,
  rightDockWidth,
  onResizeRightDock,
  toolboxHeightPercent,
  onResizeToolboxHeight,
  snapToGrid,
}) => {
  const [showGrid, setShowGrid] = useState(true);
  const [zoomPercent, setZoomPercent] = useState<number>(100);
  const [toolboxSearch, setToolboxSearch] = useState('');
  const [activeTool, setActiveTool] = useState<'pointer' | WidgetType>('pointer');
  const [openCategories, setOpenCategories] = useState<Record<string, boolean>>({
    common: true,
    inputs: true,
    containers: true,
  });

  // WinForms Properties Window State
  const [propViewTab, setPropViewTab] = useState<'properties' | 'events'>('properties');
  const [liveDomHtml, setLiveDomHtml] = useState<string | null>(null);
  const liveIframeRef = useRef<HTMLIFrameElement | null>(null);

  // Real-Browser Loopback Live Preview State
  type PreviewDevicePreset = 'free' | 'desktop' | 'tablet' | 'mobile';
  interface PreviewConsoleEntry {
    id: number;
    time: string;
    level: 'log' | 'warn' | 'error';
    message: string;
    line: number | null;
  }

  const [devicePreset, setDevicePreset] = useState<PreviewDevicePreset>('free');
  const [inspectMode, setInspectMode] = useState<boolean>(false);
  const [manualReloadTick, setManualReloadTick] = useState<number>(0);
  const [consoleOpen, setConsoleOpen] = useState<boolean>(false);
  const [previewConsoleEntries, setPreviewConsoleEntries] = useState<PreviewConsoleEntry[]>([]);
  const consoleSeqRef = useRef<number>(1);
  const [loopbackInfo, setLoopbackInfo] = useState<{
    url: string;
    origin: string;
    previewToken: string;
  } | null>(null);

  const activeHtmlFile = useMemo(() => {
    if (activeFilePath && isHtmlFilePath(activeFilePath)) {
      const exact = project.files.find((f) => f.path === activeFilePath);
      if (exact) return exact;
    }
    return project.files.find((f) => isHtmlFilePath(f.path)) || null;
  }, [activeFilePath, project.files]);

  const activeHtmlContent = activeHtmlFile
    ? liveDraftBuffers?.[activeHtmlFile.path] ?? activeHtmlFile.content
    : '';

  const isFreeformHtml = Boolean(
    activeHtmlFile &&
      isFreeformHtmlDocument(activeHtmlFile.path, activeHtmlContent, project.document.nodes.length)
  );

  const useRealBrowserPreview =
    designerMode === 'live' && Boolean(activeHtmlFile) && isFreeformHtml;

  // Launch / refresh loopback preview server for freeform HTML projects on disk
  useEffect(() => {
    if (!useRealBrowserPreview || !isTauriRuntime() || !project.diskRootPath || !activeHtmlFile) {
      setLoopbackInfo(null);
      return;
    }
    let cancelled = false;
    const root = project.diskRootPath;
    const entryPath = activeHtmlFile.path;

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
        webBuffers[f.path] = liveDraftBuffers?.[f.path] ?? f.content;
      }
    }

    void studioApi
      .studioSyncPreviewBuffers(root, webBuffers)
      .catch(() => {})
      .then(() => studioApi.launchWebPreview(root, entryPath, false))
      .then((res) => {
        if (cancelled) return;
        let origin = `http://127.0.0.1:${res.port}`;
        try {
          origin = new URL(res.url).origin;
        } catch {
          // keep loopback origin fallback
        }
        setLoopbackInfo({
          url: res.url,
          origin,
          previewToken: res.previewToken,
        });
      })
      .catch(() => {
        if (!cancelled) setLoopbackInfo(null);
      });

    return () => {
      cancelled = true;
    };
  }, [useRealBrowserPreview, project.diskRootPath, activeHtmlFile?.path]);

  // Clear preview console when switching target HTML file
  useEffect(() => {
    setPreviewConsoleEntries([]);
  }, [project.diskRootPath, activeHtmlFile?.path]);

  // Sync Inspect Element toggle state into the preview iframe
  const postInspectModeToIframe = (enabled: boolean) => {
    if (!loopbackInfo || !liveIframeRef.current?.contentWindow) return;
    try {
      liveIframeRef.current.contentWindow.postMessage(
        {
          type: 'blaze-inspect-mode',
          token: loopbackInfo.previewToken,
          enabled,
        },
        loopbackInfo.origin
      );
    } catch {
      // ignore cross-origin transient state during reload
    }
  };

  useEffect(() => {
    if (!useRealBrowserPreview || !loopbackInfo) return;
    postInspectModeToIframe(inspectMode);
  }, [inspectMode, useRealBrowserPreview, loopbackInfo]);

  // Listen for validated postMessage events from Real-Browser Preview bridge (console + inspect-select)
  useEffect(() => {
    if (!useRealBrowserPreview || !loopbackInfo || !activeHtmlFile) return;
    const onBridgeMsg = (e: MessageEvent) => {
      if (e.origin !== loopbackInfo.origin) return;
      if (!liveIframeRef.current || e.source !== liveIframeRef.current.contentWindow) return;
      if (!e.data || typeof e.data !== 'object') return;
      if (e.data.token !== loopbackInfo.previewToken) return;

      if (e.data.type === 'blaze-live-console') {
        const lvl =
          e.data.level === 'error' ? 'error' : e.data.level === 'warn' ? 'warn' : 'log';
        const message = typeof e.data.message === 'string' ? e.data.message : String(e.data.message ?? '');
        const line = typeof e.data.line === 'number' && e.data.line > 0 ? e.data.line : null;
        const now = new Date();
        const time = now.toTimeString().slice(0, 8);
        setPreviewConsoleEntries((prev) => [
          ...prev.slice(-199),
          { id: consoleSeqRef.current++, time, level: lvl, message, line },
        ]);
      } else if (e.data.type === 'blaze-inspect-select') {
        const line = typeof e.data.line === 'number' ? e.data.line : 0;
        if (line > 0) {
          onJumpToSourceLine?.(activeHtmlFile.path, line);
        }
      }
    };
    window.addEventListener('message', onBridgeMsg);
    return () => window.removeEventListener('message', onBridgeMsg);
  }, [useRealBrowserPreview, loopbackInfo, activeHtmlFile?.path, onJumpToSourceLine]);

  // Existing schema-based framework preview (preserved for @node / GTK4 / Qt / WinForms projects)
  useEffect(() => {
    if (designerMode !== 'live' || useRealBrowserPreview || !isTauriRuntime()) {
      setLiveDomHtml(null);
      return;
    }
    let cancelled = false;
    void studioApi
      .designerRenderFrameworkPreview(project.document, project.template.framework)
      .then((html) => {
        if (!cancelled) setLiveDomHtml(html);
      })
      .catch(() => {
        if (!cancelled) setLiveDomHtml(null);
      });
    return () => {
      cancelled = true;
    };
  }, [designerMode, useRealBrowserPreview, project.template.framework, project.document]);

  useEffect(() => {
    if (designerMode !== 'live' || useRealBrowserPreview) return;
    const onMsg = (e: MessageEvent) => {
      if (e.origin !== 'null') return;
      if (liveIframeRef.current && e.source !== liveIframeRef.current.contentWindow) return;
      if (e.data && e.data.type === 'blaze-preview-event' && typeof e.data.nodeId === 'string') {
        const targetNode = project.document.nodes.find((n) => n.id === e.data.nodeId);
        if (!targetNode) return;
        onTriggerLiveEvent(
          targetNode,
          e.data.eventName === 'change' ? 'change' : 'click',
          typeof e.data.value === 'string' ? e.data.value : undefined
        );
      }
    };
    window.addEventListener('message', onMsg);
    return () => window.removeEventListener('message', onMsg);
  }, [designerMode, useRealBrowserPreview, project.document.nodes, onTriggerLiveEvent]);

  const liveBrowserIframeSrc = useMemo(() => {
    if (!loopbackInfo) return null;
    const tok = encodeURIComponent(loopbackInfo.previewToken);
    return `${loopbackInfo.url}?__blaze_preview=1&token=${tok}&rev=${previewSyncRevision}_${manualReloadTick}`;
  }, [loopbackInfo, previewSyncRevision, manualReloadTick]);

  const previewConsoleErrorCount = useMemo(
    () => previewConsoleEntries.filter((e) => e.level === 'error').length,
    [previewConsoleEntries]
  );

  const deviceFrameDims = useMemo(() => {
    if (devicePreset === 'desktop') return { w: 1280, h: 800, label: 'Masaüstü · 1280×800' };
    if (devicePreset === 'tablet') return { w: 768, h: 1024, label: 'Tablet · 768×1024' };
    if (devicePreset === 'mobile') return { w: 390, h: 844, label: 'Mobil · 390×844' };
    return null;
  }, [devicePreset]);
  const [propSortMode, setPropSortMode] = useState<'categorized' | 'alphabetical'>('categorized');
  const [focusedPropInfo, setFocusedPropInfo] = useState<{ title: string; desc: string }>({
    title: 'Text',
    desc: 'Bileşen üzerinde görüntülenen metin veya başlık içeriği.',
  });

  // Canvas Drag & Resize States
  const [draggingNodeId, setDraggingNodeId] = useState<string | null>(null);
  const dragOffsetRef = useRef<{ dx: number; dy: number }>({ dx: 0, dy: 0 });

  const [resizingWidget, setResizingWidget] = useState<{
    nodeId: string;
    dir: 'e' | 's' | 'se';
    startX: number;
    startY: number;
    startW: number;
    startH: number;
  } | null>(null);

  const [resizingCanvasFrame, setResizingCanvasFrame] = useState<{
    dir: 'e' | 's' | 'se';
    startX: number;
    startY: number;
    startW: number;
    startH: number;
  } | null>(null);

  // Right Dock Border & Corner Resize States
  const [resizingDockWidth, setResizingDockWidth] = useState(false);
  const [resizingDockSplit, setResizingDockSplit] = useState(false);
  const [resizingDockCorner, setResizingDockCorner] = useState(false);

  const dockDragRef = useRef<{ startX: number; startW: number }>({
    startX: 0,
    startW: rightDockWidth,
  });
  const rightDockRef = useRef<HTMLElement>(null);
  const canvasRef = useRef<HTMLDivElement>(null);

  const selectedNode = project.document.nodes.find((n) => n.id === selectedNodeId) || null;
  const gridStep = snapToGrid ? 8 : 1;
  const zoomScale = zoomPercent / 100;

  const snapValue = (v: number) => Math.round(v / gridStep) * gridStep;

  const filteredToolbox = useMemo(() => {
    const q = toolboxSearch.trim().toLowerCase();
    if (!q) return COMPACT_TOOLBOX;
    return COMPACT_TOOLBOX.filter(
      (item) =>
        item.name.toLowerCase().includes(q) ||
        item.type.toLowerCase().includes(q) ||
        item.hint.toLowerCase().includes(q)
    );
  }, [toolboxSearch]);

  const handleCanvasDrop = (e: React.DragEvent<HTMLDivElement>) => {
    e.preventDefault();
    const widgetType = e.dataTransfer.getData('application/x-universe-widget') as WidgetType;
    if (!widgetType || !canvasRef.current) return;
    const rect = canvasRef.current.getBoundingClientRect();
    const localX = (e.clientX - rect.left) / zoomScale;
    const localY = (e.clientY - rect.top) / zoomScale;
    const x = snapValue(
      Math.max(12, Math.min(project.document.canvasWidth - 120, localX - 60))
    );
    const y = snapValue(
      Math.max(12, Math.min(project.document.canvasHeight - 36, localY - 18))
    );
    onAddWidget(widgetType, x, y);
    setActiveTool('pointer');
  };

  const handlePointerDownWidget = (e: React.MouseEvent, node: VisualNode) => {
    if (designerMode === 'live') return;
    e.stopPropagation();
    onSelectNode(node.id);
    if (!canvasRef.current) return;
    const rect = canvasRef.current.getBoundingClientRect();
    dragOffsetRef.current = {
      dx: (e.clientX - rect.left) / zoomScale - node.x,
      dy: (e.clientY - rect.top) / zoomScale - node.y,
    };
    setDraggingNodeId(node.id);
  };

  const handleWorkspacePointerMove = (e: React.MouseEvent<HTMLDivElement>) => {
    if (designerMode === 'live') return;

    if (resizingWidget) {
      const dx = (e.clientX - resizingWidget.startX) / zoomScale;
      const dy = (e.clientY - resizingWidget.startY) / zoomScale;
      onUpdateNode(resizingWidget.nodeId, (prev) => ({
        ...prev,
        width:
          resizingWidget.dir === 'e' || resizingWidget.dir === 'se'
            ? Math.max(40, snapValue(resizingWidget.startW + dx))
            : prev.width,
        height:
          resizingWidget.dir === 's' || resizingWidget.dir === 'se'
            ? Math.max(22, snapValue(resizingWidget.startH + dy))
            : prev.height,
      }));
      return;
    }

    if (resizingCanvasFrame) {
      const dx = (e.clientX - resizingCanvasFrame.startX) / zoomScale;
      const dy = (e.clientY - resizingCanvasFrame.startY) / zoomScale;
      onUpdateCanvasMeta((prev) => ({
        ...prev,
        canvasWidth:
          resizingCanvasFrame.dir === 'e' || resizingCanvasFrame.dir === 'se'
            ? Math.max(280, Math.min(960, snapValue(resizingCanvasFrame.startW + dx)))
            : prev.canvasWidth,
        canvasHeight:
          resizingCanvasFrame.dir === 's' || resizingCanvasFrame.dir === 'se'
            ? Math.max(260, Math.min(900, snapValue(resizingCanvasFrame.startH + dy)))
            : prev.canvasHeight,
      }));
      return;
    }

    if (draggingNodeId && canvasRef.current) {
      const rect = canvasRef.current.getBoundingClientRect();
      const nextX = Math.max(
        8,
        Math.min(
          project.document.canvasWidth - 48,
          snapValue((e.clientX - rect.left) / zoomScale - dragOffsetRef.current.dx)
        )
      );
      const nextY = Math.max(
        8,
        Math.min(
          project.document.canvasHeight - 24,
          snapValue((e.clientY - rect.top) / zoomScale - dragOffsetRef.current.dy)
        )
      );
      onUpdateNode(draggingNodeId, (prev) => ({
        ...prev,
        x: nextX,
        y: nextY,
      }));
    }
  };

  const handleWorkspacePointerUp = () => {
    if (draggingNodeId) setDraggingNodeId(null);
    if (resizingWidget) setResizingWidget(null);
    if (resizingCanvasFrame) setResizingCanvasFrame(null);
  };

  const isMobileStage = project.template.stage === 'stage3-mobile';
  const isDesktopStage = project.template.stage === 'stage2-desktop';

  // Build WinForms 2-column Property Rows for Selected Widget OR Form/Canvas
  const propertyRows: PropertyRowSpec[] = useMemo(() => {
    if (!selectedNode) {
      return [
        {
          key: 'FormTitle',
          label: 'Text (Başlık)',
          category: 'Görünüm',
          description: 'Form veya uygulama penceresinin başlık çubuğunda görünen metin.',
          renderValue: () => (
            <input
              aria-label="Form Text (Başlık)"
              type="text"
              value={project.document.canvasTitle}
              onFocus={() =>
                setFocusedPropInfo({
                  title: 'Text (Başlık)',
                  desc: 'Form veya uygulama penceresinin başlık çubuğunda görünen metin.',
                })
              }
              onChange={(e) =>
                onUpdateCanvasMeta((prev) => ({ ...prev, canvasTitle: e.target.value }))
              }
              className="w-full px-1.5 h-full bg-transparent text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
            />
          ),
        },
        {
          key: 'FormBackColor',
          label: 'BackColor',
          category: 'Görünüm',
          description: 'Form tuvalinin arka plan rengi (Hex veya CSS renk kodu).',
          renderValue: () => (
            <div className="flex items-center gap-1.5 px-1.5 h-full">
              <input
                type="color"
                aria-label="Form BackColor renk seçici"
                value={normalizeHexForPicker(project.document.canvasBackground, '#181a20')}
                onChange={(e) =>
                  onUpdateCanvasMeta((prev) => ({ ...prev, canvasBackground: e.target.value }))
                }
                className="w-3.5 h-3.5 p-0 border border-[#454952] rounded-xs bg-transparent cursor-pointer shrink-0"
              />
              <input
                aria-label="Form BackColor değeri"
                type="text"
                value={project.document.canvasBackground}
                onFocus={() =>
                  setFocusedPropInfo({
                    title: 'BackColor',
                    desc: 'Form tuvalinin arka plan rengi (Hex veya CSS renk kodu).',
                  })
                }
                onChange={(e) =>
                  onUpdateCanvasMeta((prev) => ({ ...prev, canvasBackground: e.target.value }))
                }
                className="flex-1 min-w-0 bg-transparent font-mono text-[#E2E4E8] focus:outline-none"
              />
            </div>
          ),
        },
        {
          key: 'FormWidth',
          label: 'Width',
          category: 'Yerleşim',
          description: 'Tasarım tuvalinin piksel cinsinden genişliği.',
          renderValue: () => (
            <input
              aria-label="Form Width"
              type="number"
              value={project.document.canvasWidth}
              onFocus={() =>
                setFocusedPropInfo({
                  title: 'Width',
                  desc: 'Tasarım tuvalinin piksel cinsinden genişliği (Kenardan da sürüklenebilir).',
                })
              }
              onChange={(e) =>
                onUpdateCanvasMeta((prev) => ({
                  ...prev,
                  canvasWidth: Math.max(260, Math.min(960, Number(e.target.value) || 360)),
                }))
              }
              className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
            />
          ),
        },
        {
          key: 'FormHeight',
          label: 'Height',
          category: 'Yerleşim',
          description: 'Tasarım tuvalinin piksel cinsinden yüksekliği.',
          renderValue: () => (
            <input
              aria-label="Form Height"
              type="number"
              value={project.document.canvasHeight}
              onFocus={() =>
                setFocusedPropInfo({
                  title: 'Height',
                  desc: 'Tasarım tuvalinin piksel cinsinden yüksekliği (Köşeden de sürüklenebilir).',
                })
              }
              onChange={(e) =>
                onUpdateCanvasMeta((prev) => ({
                  ...prev,
                  canvasHeight: Math.max(240, Math.min(920, Number(e.target.value) || 400)),
                }))
              }
              className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
            />
          ),
        },
      ];
    }

    const rows: PropertyRowSpec[] = [
      {
        key: '(Name)',
        label: '(Name)',
        category: 'Tasarım',
        description: 'Kodda ve UI Schema içinde bileşeni tanımlayan benzersiz kimlik (ID).',
        renderValue: () => (
          <div
            onClick={() =>
              setFocusedPropInfo({
                title: '(Name)',
                desc: 'Kodda ve UI Schema içinde bileşeni tanımlayan benzersiz kimlik (ID).',
              })
            }
            className="px-1.5 h-full flex items-center font-mono text-[#9DA0A8] select-all truncate"
          >
            {selectedNode.id}
          </div>
        ),
      },
      {
        key: 'Text',
        label: 'Text',
        category: 'Görünüm',
        description: 'Bileşen üzerinde görüntülenen metin veya etiket içeriği.',
        renderValue: () => (
          <input
            id="prop-text"
            aria-label="Metin / Etiket (Text)"
            type="text"
            value={selectedNode.text}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Text',
                desc: 'Bileşen üzerinde görüntülenen metin veya etiket içeriği.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({ ...prev, text: e.target.value }))
            }
            className="w-full px-1.5 h-full bg-transparent text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      },
      {
        key: 'BackColor',
        label: 'BackColor',
        category: 'Görünüm',
        description: 'Bileşenin arka plan rengi.',
        renderValue: () => (
          <div className="flex items-center gap-1.5 px-1.5 h-full">
            <input
              type="color"
              aria-label="BackColor renk seçici"
              value={normalizeHexForPicker(selectedNode.properties.background, '#2b5b84')}
              onChange={(e) =>
                onUpdateNode(selectedNode.id, (prev) => ({
                  ...prev,
                  properties: { ...prev.properties, background: e.target.value },
                }))
              }
              className="w-3.5 h-3.5 p-0 border border-[#454952] rounded-xs bg-transparent cursor-pointer shrink-0"
            />
            <input
              id="prop-bg"
              aria-label="Arka Plan Rengi (BackColor)"
              type="text"
              value={selectedNode.properties.background}
              onFocus={() =>
                setFocusedPropInfo({
                  title: 'BackColor',
                  desc: 'Bileşenin arka plan rengi (Hex kodu veya transparent).',
                })
              }
              onChange={(e) =>
                onUpdateNode(selectedNode.id, (prev) => ({
                  ...prev,
                  properties: { ...prev.properties, background: e.target.value },
                }))
              }
              className="flex-1 min-w-0 bg-transparent font-mono text-[#E2E4E8] focus:outline-none"
            />
          </div>
        ),
      },
      {
        key: 'ForeColor',
        label: 'ForeColor',
        category: 'Görünüm',
        description: 'Bileşen içindeki yazı rengi.',
        renderValue: () => (
          <div className="flex items-center gap-1.5 px-1.5 h-full">
            <input
              type="color"
              aria-label="ForeColor renk seçici"
              value={normalizeHexForPicker(selectedNode.properties.textColor, '#e2e4e8')}
              onChange={(e) =>
                onUpdateNode(selectedNode.id, (prev) => ({
                  ...prev,
                  properties: { ...prev.properties, textColor: e.target.value },
                }))
              }
              className="w-3.5 h-3.5 p-0 border border-[#454952] rounded-xs bg-transparent cursor-pointer shrink-0"
            />
            <input
              aria-label="Yazı Rengi (ForeColor)"
              type="text"
              value={selectedNode.properties.textColor}
              onFocus={() =>
                setFocusedPropInfo({
                  title: 'ForeColor',
                  desc: 'Bileşen içindeki metin ve ikon rengi.',
                })
              }
              onChange={(e) =>
                onUpdateNode(selectedNode.id, (prev) => ({
                  ...prev,
                  properties: { ...prev.properties, textColor: e.target.value },
                }))
              }
              className="flex-1 min-w-0 bg-transparent font-mono text-[#E2E4E8] focus:outline-none"
            />
          </div>
        ),
      },
      {
        key: 'FontSize',
        label: 'FontSize',
        category: 'Görünüm',
        description: 'Yazı tipi boyutu (px).',
        renderValue: () => (
          <input
            aria-label="Yazı Boyutu (FontSize)"
            type="number"
            value={selectedNode.properties.fontSize}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'FontSize',
                desc: 'Bileşen metninin piksel cinsinden boyutu.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                properties: {
                  ...prev.properties,
                  fontSize: Math.max(9, Math.min(48, Number(e.target.value) || 12)),
                },
              }))
            }
            className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      },
      {
        key: 'BorderRadius',
        label: 'BorderRadius',
        category: 'Görünüm',
        description: 'Köşe yuvarlaklığı yarıçapı (px).',
        renderValue: () => (
          <input
            aria-label="Köşe Yarıçapı (BorderRadius)"
            type="number"
            value={selectedNode.properties.borderRadius}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'BorderRadius',
                desc: 'Bileşen çerçevesinin köşe yuvarlaklık değeri (px).',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                properties: {
                  ...prev.properties,
                  borderRadius: Math.max(0, Math.min(40, Number(e.target.value) || 0)),
                },
              }))
            }
            className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      },
      {
        key: 'TextAlign',
        label: 'TextAlign',
        category: 'Görünüm',
        description: 'Metin yatay hizalama yönü (left, center, right).',
        renderValue: () => (
          <select
            aria-label="Metin Hizalama (TextAlign)"
            value={selectedNode.properties.align || 'left'}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'TextAlign',
                desc: 'Metnin bileşen içindeki yatay hizalaması.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                properties: {
                  ...prev.properties,
                  align: e.target.value as 'left' | 'center' | 'right',
                },
              }))
            }
            className="w-full px-1 h-full bg-[#1B1C1E] text-[#E2E4E8] focus:outline-none"
          >
            <option value="left">Left (Sol)</option>
            <option value="center">Center (Orta)</option>
            <option value="right">Right (Sağ)</option>
          </select>
        ),
      },
      {
        key: 'X',
        label: 'Location.X',
        category: 'Yerleşim',
        description: 'Bileşenin sol üst köşesinin yatay konumu (px).',
        renderValue: () => (
          <input
            aria-label="Konum X"
            type="number"
            value={selectedNode.x}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Location.X',
                desc: 'Tuval sol kenarına olan yatay uzaklık (px).',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                x: Number(e.target.value) || 0,
              }))
            }
            className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      },
      {
        key: 'Y',
        label: 'Location.Y',
        category: 'Yerleşim',
        description: 'Bileşenin sol üst köşesinin dikey konumu (px).',
        renderValue: () => (
          <input
            aria-label="Konum Y"
            type="number"
            value={selectedNode.y}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Location.Y',
                desc: 'Tuval üst kenarına olan dikey uzaklık (px).',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                y: Number(e.target.value) || 0,
              }))
            }
            className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      },
      {
        key: 'Width',
        label: 'Size.Width',
        category: 'Yerleşim',
        description: 'Bileşen genişliği (px). Tuval üzerinden kenar tutamacıyla da boyutlandırılabilir.',
        renderValue: () => (
          <input
            aria-label="Genişlik (Width)"
            type="number"
            value={selectedNode.width}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Size.Width',
                desc: 'Bileşen genişliği (px). Sağ kenar veya köşeden sürükleyerek de değiştirebilirsiniz.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                width: Math.max(40, Number(e.target.value) || 40),
              }))
            }
            className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      },
      {
        key: 'Height',
        label: 'Size.Height',
        category: 'Yerleşim',
        description: 'Bileşen yüksekliği (px). Tuval üzerinden köşe tutamacıyla da boyutlandırılabilir.',
        renderValue: () => (
          <input
            aria-label="Yükseklik (Height)"
            type="number"
            value={selectedNode.height}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Size.Height',
                desc: 'Bileşen yüksekliği (px). Alt kenar veya köşeden sürükleyerek de değiştirebilirsiniz.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                height: Math.max(22, Number(e.target.value) || 22),
              }))
            }
            className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      },
      {
        key: 'Enabled',
        label: 'Enabled',
        category: 'Davranış',
        description: 'Bileşenin kullanıcı etkileşimine açık olup olmadığını belirler.',
        renderValue: () => (
          <select
            aria-label="Etkin (Enabled)"
            value={selectedNode.enabled ? 'true' : 'false'}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Enabled',
                desc: 'Bileşenin kullanıcı etkileşimine açık olup olmadığını belirler.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                enabled: e.target.value === 'true',
              }))
            }
            className="w-full px-1 h-full bg-[#1B1C1E] font-mono text-[#E2E4E8] focus:outline-none"
          >
            <option value="true">True</option>
            <option value="false">False</option>
          </select>
        ),
      },
      {
        key: 'Visible',
        label: 'Visible',
        category: 'Davranış',
        description: 'Bileşenin çalışma zamanında görünür olup olmadığını belirler.',
        renderValue: () => (
          <select
            aria-label="Görünür (Visible)"
            value={selectedNode.visible ? 'true' : 'false'}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Visible',
                desc: 'Bileşenin form üzerinde görünür olup olmadığını belirler.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                visible: e.target.value === 'true',
              }))
            }
            className="w-full px-1 h-full bg-[#1B1C1E] font-mono text-[#E2E4E8] focus:outline-none"
          >
            <option value="true">True</option>
            <option value="false">False</option>
          </select>
        ),
      },
    ];

    if (selectedNode.type === 'TextInput') {
      rows.push({
        key: 'Placeholder',
        label: 'Placeholder',
        category: 'Görünüm',
        description: 'Alan boşken gösterilen ipucu metni.',
        renderValue: () => (
          <input
            aria-label="Placeholder ipucu metni"
            type="text"
            value={selectedNode.properties.placeholder || ''}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Placeholder',
                desc: 'Giriş kutusu boşken gösterilen yardımcı ipucu metni.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                properties: { ...prev.properties, placeholder: e.target.value },
              }))
            }
            className="w-full px-1.5 h-full bg-transparent text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      });
    }

    if (selectedNode.type === 'CheckBox') {
      rows.push({
        key: 'Checked',
        label: 'Checked',
        category: 'Davranış',
        description: 'Onay kutusunun varsayılan seçili durumu.',
        renderValue: () => (
          <select
            aria-label="Seçili Durumu (Checked)"
            value={selectedNode.properties.checked ? 'true' : 'false'}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Checked',
                desc: 'Onay kutusunun varsayılan işaretli (True/False) durumu.',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                properties: { ...prev.properties, checked: e.target.value === 'true' },
              }))
            }
            className="w-full px-1 h-full bg-[#1B1C1E] font-mono text-[#E2E4E8] focus:outline-none"
          >
            <option value="true">True</option>
            <option value="false">False</option>
          </select>
        ),
      });
    }

    if (selectedNode.type === 'Slider') {
      rows.push({
        key: 'Value',
        label: 'Value',
        category: 'Davranış',
        description: 'Kaydırıcının başlangıç yüzdelik değeri (0 - 100).',
        renderValue: () => (
          <input
            aria-label="Kaydırıcı Değeri (Value)"
            type="number"
            min={0}
            max={100}
            value={selectedNode.properties.sliderValue ?? 65}
            onFocus={() =>
              setFocusedPropInfo({
                title: 'Value',
                desc: 'Kaydırıcının başlangıç sayısal değeri (0 - 100).',
              })
            }
            onChange={(e) =>
              onUpdateNode(selectedNode.id, (prev) => ({
                ...prev,
                properties: {
                  ...prev.properties,
                  sliderValue: Math.max(0, Math.min(100, Number(e.target.value) || 0)),
                },
              }))
            }
            className="w-full px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
          />
        ),
      });
    }

    return rows;
  }, [selectedNode, project.document, onUpdateNode, onUpdateCanvasMeta]);

  const groupedCategories: Array<'Tasarım' | 'Görünüm' | 'Yerleşim' | 'Davranış'> = [
    'Tasarım',
    'Görünüm',
    'Yerleşim',
    'Davranış',
  ];

  return (
    <div className="h-full flex min-w-0 bg-[#161719]">
      {/* CENTER-RIGHT: VISUAL PREVIEW & DRAG-DROP CANVAS */}
      <div className="flex-1 flex flex-col min-w-0">
        {/* Designer Toolbar (Calm Android Studio / WinForms Designer Bar) */}
        <div className="h-8 px-2 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between gap-1.5 shrink-0 min-w-0">
          <div className="flex items-center gap-0.5 bg-[#18191B] p-0.5 rounded-sm border border-[#2B2D30] min-w-0 overflow-x-auto">
            <button
              type="button"
              data-testid="designer-mode-design"
              onClick={() => onChangeDesignerMode('design')}
              className={`px-2 py-0.5 rounded-sm text-[11px] font-medium transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                designerMode === 'design'
                  ? 'bg-[#2B313A] text-[#E2E4E8]'
                  : 'text-[#8F939B] hover:text-[#D4D6DC]'
              }`}
            >
              Tasarım
            </button>
            <button
              type="button"
              onClick={() => onChangeDesignerMode('blueprint')}
              className={`px-2 py-0.5 rounded-sm text-[11px] font-medium transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                designerMode === 'blueprint'
                  ? 'bg-[#2B313A] text-[#E2E4E8]'
                  : 'text-[#8F939B] hover:text-[#D4D6DC]'
              }`}
            >
              Blueprint
            </button>
            <button
              type="button"
              data-testid="designer-mode-live"
              onClick={() => onChangeDesignerMode('live')}
              className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-sm text-[11px] font-medium transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
                designerMode === 'live'
                  ? 'bg-[#26352B] text-[#9CC4A5]'
                  : 'text-[#8F939B] hover:text-[#D4D6DC]'
              }`}
            >
              <Play className="w-3 h-3 text-[#65A372]" />
              Canlı Ön İzleme
            </button>
          </div>

          <div className="flex items-center gap-1.5 text-[11px] text-[#8F939B] shrink-0">
            {useRealBrowserPreview ? (
              <>
                <div className="flex items-center gap-0.5 bg-[#18191B] p-0.5 rounded-sm border border-[#2B2D30]">
                  <button
                    type="button"
                    data-testid="preview-device-free"
                    title="Serbest (%100 tam alan)"
                    onClick={() => setDevicePreset('free')}
                    className={`px-1.5 py-0.5 rounded-sm text-[10.5px] transition-colors cursor-pointer ${
                      devicePreset === 'free'
                        ? 'bg-[#2B313A] text-[#E2E4E8]'
                        : 'text-[#8F939B] hover:text-[#D4D6DC]'
                    }`}
                  >
                    Serbest
                  </button>
                  <button
                    type="button"
                    data-testid="preview-device-desktop"
                    title="Masaüstü (1280×800)"
                    onClick={() => setDevicePreset('desktop')}
                    className={`p-1 rounded-sm transition-colors cursor-pointer ${
                      devicePreset === 'desktop'
                        ? 'bg-[#2B313A] text-[#E2E4E8]'
                        : 'text-[#8F939B] hover:text-[#D4D6DC]'
                    }`}
                  >
                    <Monitor className="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    data-testid="preview-device-tablet"
                    title="Tablet (768×1024)"
                    onClick={() => setDevicePreset('tablet')}
                    className={`p-1 rounded-sm transition-colors cursor-pointer ${
                      devicePreset === 'tablet'
                        ? 'bg-[#2B313A] text-[#E2E4E8]'
                        : 'text-[#8F939B] hover:text-[#D4D6DC]'
                    }`}
                  >
                    <Tablet className="w-3 h-3" />
                  </button>
                  <button
                    type="button"
                    data-testid="preview-device-mobile"
                    title="Mobil (390×844)"
                    onClick={() => setDevicePreset('mobile')}
                    className={`p-1 rounded-sm transition-colors cursor-pointer ${
                      devicePreset === 'mobile'
                        ? 'bg-[#2B313A] text-[#E2E4E8]'
                        : 'text-[#8F939B] hover:text-[#D4D6DC]'
                    }`}
                  >
                    <Smartphone className="w-3 h-3" />
                  </button>
                </div>

                {devicePreset !== 'free' && (
                  <select
                    aria-label="Cihaz ön izleme yakınlaştırma oranı"
                    value={zoomPercent}
                    onChange={(e) => setZoomPercent(Number(e.target.value))}
                    className="h-6 px-1.5 text-[10.5px] font-mono bg-[#18191B] border border-[#2F3136] rounded-sm text-[#CCCCCC] focus:outline-none focus:border-[#3B6EA5]"
                  >
                    <option value={50}>%50</option>
                    <option value={75}>%75</option>
                    <option value={90}>%90</option>
                    <option value={100}>%100</option>
                  </select>
                )}

                <button
                  type="button"
                  data-testid="preview-inspect-toggle"
                  disabled={!loopbackInfo}
                  title={
                    loopbackInfo
                      ? 'Öğeyi İncele (Ön izlemede bir öğeye tıklayınca koddaki satırına zıplar)'
                      : 'Öğeyi İncele için proje disk klasörü açık olmalıdır'
                  }
                  onClick={() => setInspectMode((v) => !v)}
                  className={`inline-flex items-center gap-1 px-1.5 py-1 rounded-sm border text-[10.5px] transition-colors shrink-0 ${
                    !loopbackInfo
                      ? 'opacity-40 cursor-not-allowed border-transparent text-[#7E828C]'
                      : inspectMode
                        ? 'bg-[#1E3552] border-[#3B82F6] text-[#BFDBFE] cursor-pointer'
                        : 'bg-[#18191B] border-[#2F3136] text-[#B8BCC4] hover:text-white cursor-pointer'
                  }`}
                >
                  <Crosshair className="w-3 h-3" />
                  <span className="hidden xl:inline">İncele</span>
                </button>

                <button
                  type="button"
                  data-testid="preview-reload-btn"
                  title="Ön İzlemeyi Yenile"
                  onClick={() => setManualReloadTick((t) => t + 1)}
                  className="p-1 rounded-sm border border-[#2F3136] bg-[#18191B] text-[#B8BCC4] hover:text-white transition-colors cursor-pointer shrink-0"
                >
                  <RefreshCw className="w-3 h-3" />
                </button>

                {project.diskRootPath && activeHtmlFile && onLaunchExternalPreview && (
                  <button
                    type="button"
                    data-testid="preview-open-external-btn"
                    title="Harici Sistem Tarayıcısında Aç"
                    onClick={() => onLaunchExternalPreview(activeHtmlFile.path)}
                    className="p-1 rounded-sm border border-[#2F3136] bg-[#18191B] text-[#B8BCC4] hover:text-white transition-colors cursor-pointer shrink-0"
                  >
                    <ExternalLink className="w-3 h-3" />
                  </button>
                )}
              </>
            ) : (
              <>
                <span className="hidden 2xl:inline font-mono text-[10.5px] text-[#777B84]">
                  {project.document.canvasWidth}×{project.document.canvasHeight}
                </span>
                <select
                  aria-label="Tuval yakınlaştırma oranı"
                  value={zoomPercent}
                  onChange={(e) => setZoomPercent(Number(e.target.value))}
                  className="h-6 px-1.5 text-[10.5px] font-mono bg-[#18191B] border border-[#2F3136] rounded-sm text-[#CCCCCC] focus:outline-none focus:border-[#3B6EA5]"
                >
                  <option value={75}>%75</option>
                  <option value={90}>%90</option>
                  <option value={100}>%100</option>
                  <option value={125}>%125</option>
                </select>
                <button
                  type="button"
                  aria-label="Hizalama ızgarasını aç/kapat"
                  title="Hizalama Izgarası"
                  onClick={() => setShowGrid(!showGrid)}
                  className={`p-1 rounded-sm border transition-colors cursor-pointer shrink-0 ${
                    showGrid
                      ? 'bg-[#282A2F] border-[#3A3E46] text-[#DCDFE6]'
                      : 'bg-transparent border-transparent text-[#7E828C] hover:text-[#DCDFE6]'
                  }`}
                >
                  <Grid className="w-3.5 h-3.5" />
                </button>
              </>
            )}
          </div>
        </div>

        {/* Canvas or Real-Browser Preview Surface */}
        {useRealBrowserPreview ? (
          <div className="flex-1 min-h-0 flex flex-col bg-[#141517] overflow-hidden">
            {devicePreset === 'free' ? (
              <div className="flex-1 min-h-0 w-full relative bg-white">
                {liveBrowserIframeSrc ? (
                  <iframe
                    ref={liveIframeRef}
                    title="Canlı Gerçek Tarayıcı Ön İzlemesi"
                    data-testid="real-browser-live-iframe"
                    sandbox="allow-scripts allow-forms allow-modals allow-popups allow-same-origin"
                    src={liveBrowserIframeSrc}
                    onLoad={() => postInspectModeToIframe(inspectMode)}
                    className="w-full h-full border-0 block bg-white"
                  />
                ) : (
                  <iframe
                    ref={liveIframeRef}
                    title="Canlı HTML Ön İzlemesi (Fallback)"
                    data-testid="real-browser-fallback-iframe"
                    sandbox="allow-scripts allow-forms allow-modals"
                    srcDoc={activeHtmlContent}
                    className="w-full h-full border-0 block bg-white"
                  />
                )}
              </div>
            ) : (
              <div className="flex-1 min-h-0 overflow-auto p-5 flex bg-[#151618] ide-grid-bg">
                <div
                  className="m-auto shrink-0 border border-[#34373E] rounded-md shadow-2xl bg-[#1E1F22] overflow-hidden"
                  style={{
                    width: deviceFrameDims?.w ?? 1280,
                    transform: zoomPercent !== 100 ? `scale(${zoomPercent / 100})` : undefined,
                    transformOrigin: 'top center',
                  }}
                >
                  <div className="h-6 px-2.5 bg-[#23252A] border-b border-[#30333A] flex items-center justify-between text-[10.5px] font-mono text-[#9DA0A8]">
                    <span>{activeHtmlFile?.path}</span>
                    <span>{deviceFrameDims?.label}</span>
                  </div>
                  <div style={{ width: deviceFrameDims?.w ?? 1280, height: deviceFrameDims?.h ?? 800 }}>
                    {liveBrowserIframeSrc ? (
                      <iframe
                        ref={liveIframeRef}
                        title="Canlı Gerçek Tarayıcı Ön İzlemesi"
                        data-testid="real-browser-live-iframe"
                        sandbox="allow-scripts allow-forms allow-modals allow-popups allow-same-origin"
                        src={liveBrowserIframeSrc}
                        onLoad={() => postInspectModeToIframe(inspectMode)}
                        className="w-full h-full border-0 block bg-white"
                      />
                    ) : (
                      <iframe
                        ref={liveIframeRef}
                        title="Canlı HTML Ön İzlemesi (Fallback)"
                        data-testid="real-browser-fallback-iframe"
                        sandbox="allow-scripts allow-forms allow-modals"
                        srcDoc={activeHtmlContent}
                        className="w-full h-full border-0 block bg-white"
                      />
                    )}
                  </div>
                </div>
              </div>
            )}

            {/* Collapsible Preview Console Drawer */}
            <div className="border-t border-[#2B2D30] bg-[#1A1B1E] shrink-0">
              <div className="h-6 px-2.5 flex items-center justify-between text-[11px] font-mono text-[#9DA0A8]">
                <button
                  type="button"
                  data-testid="preview-console-toggle"
                  onClick={() => setConsoleOpen((v) => !v)}
                  className="inline-flex items-center gap-1.5 hover:text-[#E2E4E8] cursor-pointer"
                >
                  <Terminal className="w-3 h-3 text-[#7E828C]" />
                  <span>Ön İzleme Konsolu ({previewConsoleEntries.length})</span>
                  {previewConsoleErrorCount > 0 && (
                    <span className="px-1.5 py-0.2 rounded-xs bg-[#4C1D24] text-[#FCA5A5] text-[10px]">
                      {previewConsoleErrorCount} hata
                    </span>
                  )}
                  {consoleOpen ? (
                    <ChevronDown className="w-3 h-3" />
                  ) : (
                    <ChevronUp className="w-3 h-3" />
                  )}
                </button>
                <div className="flex items-center gap-2">
                  {previewConsoleEntries.length > 0 && (
                    <button
                      type="button"
                      onClick={() => setPreviewConsoleEntries([])}
                      className="text-[10.5px] text-[#858992] hover:text-[#DCDFE6] cursor-pointer"
                    >
                      Temizle
                    </button>
                  )}
                </div>
              </div>
              {consoleOpen && (
                <div
                  data-testid="preview-console-list"
                  className="h-32 overflow-y-auto border-t border-[#26282C] bg-[#141517] px-2.5 py-1.5 font-mono text-[11px] space-y-1"
                >
                  {previewConsoleEntries.length === 0 ? (
                    <div className="text-[#6E727A]">Henüz konsol çıktısı veya hata yok.</div>
                  ) : (
                    previewConsoleEntries.map((entry) => (
                      <div
                        key={entry.id}
                        className={`flex items-start justify-between gap-2 ${
                          entry.level === 'error'
                            ? 'text-[#F87171]'
                            : entry.level === 'warn'
                              ? 'text-[#FBBF24]'
                              : 'text-[#CBD5E1]'
                        }`}
                      >
                        <div className="min-w-0 break-all">
                          <span className="text-[#64748B] mr-1.5">[{entry.time}]</span>
                          <span className="uppercase text-[10px] mr-1.5">[{entry.level}]</span>
                          <span>{entry.message}</span>
                        </div>
                        {entry.line && activeHtmlFile && onJumpToSourceLine && (
                          <button
                            type="button"
                            onClick={() => onJumpToSourceLine(activeHtmlFile.path, entry.line!)}
                            className="shrink-0 text-[10.5px] text-[#60A5FA] hover:underline cursor-pointer"
                          >
                            :{entry.line}
                          </button>
                        )}
                      </div>
                    ))
                  )}
                </div>
              )}
            </div>
          </div>
        ) : (
        <div
          onMouseMove={handleWorkspacePointerMove}
          onMouseUp={handleWorkspacePointerUp}
          onClick={() => onSelectNode(null)}
          className={`flex-1 overflow-auto p-5 flex ${
            showGrid ? 'ide-grid-bg bg-[#151618]' : 'bg-[#151618]'
          }`}
        >
          {/* Resizable Form / Window / Mobile Device Frame (m-auto avoids left-clip on overflow) */}
          <div
            onClick={(e) => e.stopPropagation()}
            className={`relative border shadow-xl transition-colors shrink-0 m-auto ${
              isMobileStage
                ? 'rounded-[24px] border-[#353840] bg-[#121316]'
                : 'rounded-sm border-[#34373E] bg-[#1A1C20]'
            }`}
            style={{
              width: project.document.canvasWidth,
              transform: zoomPercent !== 100 ? `scale(${zoomPercent / 100})` : undefined,
              transformOrigin: 'top center',
            }}
          >
            {/* Simulated Native Titlebar */}
            <div
              onClick={() => onSelectNode(null)}
              className="px-3 py-1.5 bg-[#23252A] border-b border-[#30333A] flex items-center justify-between text-xs select-none cursor-pointer"
            >
              <div className="flex items-center gap-2 min-w-0">
                {isMobileStage ? (
                  <Smartphone className="w-3.5 h-3.5 text-[#9DA0A8] shrink-0" />
                ) : (
                  <Laptop className="w-3.5 h-3.5 text-[#9DA0A8] shrink-0" />
                )}
                <span className="font-medium text-[#DCDFE6] truncate">
                  {project.document.canvasTitle}
                </span>
              </div>
              <div className="flex items-center gap-1.5 shrink-0">
                <span className="text-[10px] font-mono text-[#858992]">
                  {isDesktopStage
                    ? project.template.framework === 'rust-gtk4'
                      ? 'GTK4'
                      : project.template.framework === 'csharp-winforms'
                        ? 'WinForms [Design]'
                        : 'Desktop'
                    : isMobileStage
                      ? 'Mobile'
                      : 'Web DOM'}
                </span>
                <div className="flex items-center gap-1 ml-1">
                  <span className="w-2 h-2 rounded-xs bg-[#383B42]" />
                  <span className="w-2 h-2 rounded-xs bg-[#383B42]" />
                </div>
              </div>
            </div>

            {/* Interactive Drop & Widget Canvas */}
            <div
              ref={canvasRef}
              data-testid="visual-designer-canvas"
              onDragOver={(e) => e.preventDefault()}
              onDrop={handleCanvasDrop}
              onClick={(e) => {
                if (activeTool !== 'pointer' && designerMode !== 'live' && canvasRef.current) {
                  const rect = canvasRef.current.getBoundingClientRect();
                  onAddWidget(
                    activeTool,
                    snapValue(Math.max(12, (e.clientX - rect.left) / zoomScale - 50)),
                    snapValue(Math.max(12, (e.clientY - rect.top) / zoomScale - 16))
                  );
                  setActiveTool('pointer');
                  return;
                }
                onSelectNode(null);
              }}
              className={`relative select-none overflow-hidden ${
                activeTool !== 'pointer' ? 'cursor-crosshair' : ''
              }`}
              style={{
                width: project.document.canvasWidth,
                height: project.document.canvasHeight,
                background:
                  designerMode === 'blueprint' ? '#131D29' : project.document.canvasBackground,
              }}
            >
              {designerMode === 'live' && liveDomHtml !== null ? (
                <iframe
                  ref={liveIframeRef}
                  title="Canlı WebView DOM Ön İzlemesi"
                  data-testid="designer-live-dom-iframe"
                  sandbox="allow-scripts"
                  srcDoc={liveDomHtml}
                  className="w-full h-full border-0 block"
                />
              ) : designerMode === 'design' && isFreeformHtml && project.document.nodes.length === 0 ? (
                <div className="w-full h-full flex flex-col items-center justify-center p-6 text-center gap-3">
                  <Code2 className="w-7 h-7 text-[#60A5FA]" />
                  <div className="text-xs font-medium text-[#E2E4E8]">
                    Bu dosya serbest HTML/CSS içeriyor
                  </div>
                  <p className="text-[11px] text-[#8F939B] max-w-[280px] leading-relaxed">
                    Dışarıdan yapıştırılan HTML, Bootstrap, CSS ve yerel görselleri tarayıcıdaki
                    birebir görünümüyle görmek için Canlı Ön İzleme modunu kullanın.
                  </p>
                  <button
                    type="button"
                    data-testid="switch-to-live-preview-btn"
                    onClick={(e) => {
                      e.stopPropagation();
                      onChangeDesignerMode('live');
                    }}
                    className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-sm bg-[#26352B] hover:bg-[#2F4637] border border-[#3E624A] text-[11.5px] font-medium text-[#B7E4C1] cursor-pointer transition-colors"
                  >
                    <Play className="w-3 h-3" />
                    Canlı Ön İzlemeye Geç
                  </button>
                </div>
              ) : (
                project.document.nodes.map((node) => {
                if (!node.visible) return null;
                const isSelected = selectedNodeId === node.id;
                const isBlueprint = designerMode === 'blueprint';

                return (
                  <div
                    key={node.id}
                    data-widget-id={node.id}
                    onMouseDown={(e) => handlePointerDownWidget(e, node)}
                    onClick={(e) => {
                      e.stopPropagation();
                      onSelectNode(node.id);
                    }}
                    onDoubleClick={(e) => {
                      e.stopPropagation();
                      onDoubleClickNode(node.id);
                    }}
                    title={`${node.id} (${node.type}) — Koddaki satırına gitmek için çift tıklayın`}
                    style={{
                      position: 'absolute',
                      left: node.x,
                      top: node.y,
                      width: node.width,
                      height: node.height,
                      opacity: node.enabled ? 1 : 0.55,
                    }}
                    className={`group ${
                      designerMode === 'live' ? 'cursor-pointer' : 'cursor-move'
                    } ${
                      isSelected && designerMode !== 'live'
                        ? 'ring-1 ring-[#5A8AC2] z-20'
                        : designerMode !== 'live'
                          ? 'hover:ring-1 hover:ring-[#5A8AC2]/50 z-10'
                          : 'z-10'
                    }`}
                  >
                    {isBlueprint ? (
                      <div className="w-full h-full border border-[#4E76A1]/80 bg-[#1B2C3F]/45 rounded-xs flex flex-col justify-center px-2 text-[10.5px] font-mono text-[#B7CCE3] overflow-hidden">
                        <div className="font-medium truncate">
                          {node.type}#{node.id}
                        </div>
                        <div className="text-[9.5px] text-[#8EA9C7] truncate">
                          ({node.x}, {node.y}) · {node.width}×{node.height}
                        </div>
                      </div>
                    ) : (
                      renderVisualWidget(node, designerMode === 'live', onTriggerLiveEvent)
                    )}

                    {/* WinForms Selection Grab Handles (Right, Bottom, and Bottom-Right Corner Interactive Resizers) */}
                    {isSelected && designerMode !== 'live' && (
                      <>
                        <span className="absolute -top-4 left-0 px-1 py-0 rounded-xs bg-[#263547] border border-[#3E6288] text-[9.5px] font-mono text-[#E2E4E8] whitespace-nowrap pointer-events-none">
                          {node.id} ({node.width}×{node.height})
                        </span>

                        {/* Corner visual squares */}
                        <span className="w-1.5 h-1.5 bg-[#E2E4E8] border border-[#2B5B84] absolute -top-1 -left-1 pointer-events-none" />
                        <span className="w-1.5 h-1.5 bg-[#E2E4E8] border border-[#2B5B84] absolute -top-1 -right-1 pointer-events-none" />
                        <span className="w-1.5 h-1.5 bg-[#E2E4E8] border border-[#2B5B84] absolute -bottom-1 -left-1 pointer-events-none" />

                        {/* Right edge resize handle */}
                        <div
                          aria-label={`${node.id} sağ kenardan boyutlandır`}
                          onMouseDown={(e) => {
                            e.stopPropagation();
                            setResizingWidget({
                              nodeId: node.id,
                              dir: 'e',
                              startX: e.clientX,
                              startY: e.clientY,
                              startW: node.width,
                              startH: node.height,
                            });
                          }}
                          className="w-2 h-3 bg-[#E2E4E8] border border-[#2B5B84] absolute top-1/2 -translate-y-1/2 -right-1 cursor-ew-resize"
                        />

                        {/* Bottom edge resize handle */}
                        <div
                          aria-label={`${node.id} alt kenardan boyutlandır`}
                          onMouseDown={(e) => {
                            e.stopPropagation();
                            setResizingWidget({
                              nodeId: node.id,
                              dir: 's',
                              startX: e.clientX,
                              startY: e.clientY,
                              startW: node.width,
                              startH: node.height,
                            });
                          }}
                          className="w-3 h-2 bg-[#E2E4E8] border border-[#2B5B84] absolute left-1/2 -translate-x-1/2 -bottom-1 cursor-ns-resize"
                        />

                        {/* Bottom-Right 2D corner resize handle */}
                        <div
                          aria-label={`${node.id} köşeden boyutlandır`}
                          onMouseDown={(e) => {
                            e.stopPropagation();
                            setResizingWidget({
                              nodeId: node.id,
                              dir: 'se',
                              startX: e.clientX,
                              startY: e.clientY,
                              startW: node.width,
                              startH: node.height,
                            });
                          }}
                          className="w-2.5 h-2.5 bg-[#E2E4E8] border border-[#2B5B84] absolute -bottom-1.5 -right-1.5 cursor-nwse-resize"
                        />
                      </>
                    )}
                  </div>
                );
              })
              )}
            </div>

            {/* Form / Window Frame Edge & Corner Resize Handles (WinForms Form Resizer) */}
            {designerMode !== 'live' && (
              <>
                <div
                  aria-label="Form penceresini sağ kenardan boyutlandır"
                  title="Form genişliğini sürükleyerek değiştir"
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    setResizingCanvasFrame({
                      dir: 'e',
                      startX: e.clientX,
                      startY: e.clientY,
                      startW: project.document.canvasWidth,
                      startH: project.document.canvasHeight,
                    });
                  }}
                  className="w-1.5 h-6 bg-[#4D525D] hover:bg-[#5A8AC2] absolute top-1/2 -translate-y-1/2 -right-2 rounded-xs cursor-ew-resize"
                />
                <div
                  aria-label="Form penceresini alt kenardan boyutlandır"
                  title="Form yüksekliğini sürükleyerek değiştir"
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    setResizingCanvasFrame({
                      dir: 's',
                      startX: e.clientX,
                      startY: e.clientY,
                      startW: project.document.canvasWidth,
                      startH: project.document.canvasHeight,
                    });
                  }}
                  className="w-6 h-1.5 bg-[#4D525D] hover:bg-[#5A8AC2] absolute left-1/2 -translate-x-1/2 -bottom-2 rounded-xs cursor-ns-resize"
                />
                <div
                  aria-label="Form penceresini köşeden boyutlandır"
                  title="Form penceresini köşeden boyutlandır"
                  onMouseDown={(e) => {
                    e.stopPropagation();
                    setResizingCanvasFrame({
                      dir: 'se',
                      startX: e.clientX,
                      startY: e.clientY,
                      startW: project.document.canvasWidth,
                      startH: project.document.canvasHeight,
                    });
                  }}
                  className="w-2.5 h-2.5 bg-[#8F939B] hover:bg-[#5A8AC2] border border-[#181818] absolute -bottom-2 -right-2 cursor-nwse-resize"
                />
              </>
            )}
          </div>
        </div>
        )}

        {/* Designer Status Strip */}
        <div className="h-6 px-3 bg-[#1E1F22] border-t border-[#2B2D30] flex items-center justify-between text-[11px] text-[#858992] font-mono shrink-0">
          <span className="truncate">
            {useRealBrowserPreview
              ? `Gerçek Tarayıcı Ön İzleme · ${activeHtmlFile?.path ?? ''}${inspectMode ? ' · İnceleme Aktif' : ''}`
              : activeTool !== 'pointer'
                ? `Yerleştirme Aracı: ${activeTool} (Tuvale tıklayın)`
                : designerMode === 'design'
                  ? 'Tasarım Modu'
                  : designerMode === 'blueprint'
                    ? 'Blueprint Şema'
                    : 'Canlı Çalıştırma'}
          </span>
          <span className="shrink-0">
            {useRealBrowserPreview
              ? deviceFrameDims
                ? deviceFrameDims.label
                : 'Serbest · %100'
              : selectedNode
                ? `${selectedNode.id} · ${selectedNode.x},${selectedNode.y} · ${selectedNode.width}×${selectedNode.height}`
                : `Form · ${project.document.canvasWidth}×${project.document.canvasHeight}`}
          </span>
        </div>
      </div>

      {!useRealBrowserPreview && (
      <>
      {/* VERTICAL RESIZE SASH BETWEEN DESIGNER CANVAS AND RIGHT DOCK */}
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Araç kutusu ve özellikler panelini boyutlandır"
        data-active={resizingDockWidth}
        onPointerDown={(e) => {
          e.preventDefault();
          e.currentTarget.setPointerCapture(e.pointerId);
          dockDragRef.current = {
            startX: e.clientX,
            startW: rightDockWidth,
          };
          setResizingDockWidth(true);
        }}
        onPointerMove={(e) => {
          if (!resizingDockWidth) return;
          const delta = dockDragRef.current.startX - e.clientX;
          onResizeRightDock(dockDragRef.current.startW + delta);
        }}
        onPointerUp={(e) => {
          if (!resizingDockWidth) return;
          e.currentTarget.releasePointerCapture(e.pointerId);
          setResizingDockWidth(false);
        }}
        className="ide-sash-v -ml-[2px] -mr-[2px]"
      />

      {/* FAR-RIGHT DOCK: STACKED COMPACT WINFORMS TOOLBOX (TOP) + 2-COLUMN PROPERTIES GRID (BOTTOM) */}
      <aside
        ref={rightDockRef}
        style={{ width: rightDockWidth }}
        className="bg-[#1B1C1E] border-l border-[#2B2D30] flex flex-col shrink-0 min-h-0 select-none relative"
      >
        {/* TOP HALF: COMPACT WINFORMS / ANDROID STUDIO TOOLBOX */}
        <div
          style={{ height: `${toolboxHeightPercent}%` }}
          className="flex flex-col min-h-0 shrink-0"
        >
          <div className="h-7 px-2.5 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between text-[11.5px] font-medium text-[#D4D6DC] shrink-0">
            <span>Araç Kutusu (Toolbox)</span>
            <span className="text-[10.5px] font-normal text-[#7E828C]">Sürükle / Tıkla</span>
          </div>

          {/* Slim Search Input */}
          <div className="p-1.5 border-b border-[#26282C] bg-[#1B1C1E] shrink-0">
            <div className="relative">
              <Search className="w-3 h-3 text-[#777B84] absolute left-2 top-1/2 -translate-y-1/2" />
              <input
                type="search"
                value={toolboxSearch}
                onChange={(e) => setToolboxSearch(e.target.value)}
                placeholder="Araç kutusunda ara..."
                aria-label="Araç kutusunda bileşen ara"
                className="w-full pl-6 pr-2 py-0.5 text-[11px] bg-[#141517] border border-[#2D3036] rounded-xs text-[#DCDFE6] placeholder-[#6E727A] focus:outline-none focus:border-[#3B6EA5]"
              />
            </div>
          </div>

          {/* Compact WinForms Tree List */}
          <div className="flex-1 overflow-y-auto py-1 text-[11.5px]">
            {/* Pointer Tool Row */}
            <button
              type="button"
              onClick={() => setActiveTool('pointer')}
              className={`w-full h-[22px] px-2.5 flex items-center gap-2 text-left transition-colors cursor-pointer ${
                activeTool === 'pointer'
                  ? 'bg-[#263547] text-[#E8ECEF]'
                  : 'text-[#B8BCC4] hover:bg-[#24262A] hover:text-[#E2E4E8]'
              }`}
            >
              <MousePointer className="w-3 h-3 text-[#9DA0A8] shrink-0" />
              <span className="truncate">Pointer (Seçim)</span>
            </button>

            {TOOLBOX_CATEGORIES.map((cat) => {
              const items = filteredToolbox.filter((i) => i.category === cat.id);
              if (items.length === 0) return null;
              const isOpen = openCategories[cat.id] ?? true;

              return (
                <div key={cat.id} className="mt-0.5">
                  <button
                    type="button"
                    aria-expanded={isOpen}
                    onClick={() =>
                      setOpenCategories((prev) => ({ ...prev, [cat.id]: !isOpen }))
                    }
                    className="w-full h-[22px] px-1.5 flex items-center gap-1 text-[11px] font-medium text-[#9DA0A8] hover:text-[#DCDFE6] hover:bg-[#222428] cursor-pointer"
                  >
                    {isOpen ? (
                      <ChevronDown className="w-3 h-3 shrink-0" />
                    ) : (
                      <ChevronRight className="w-3 h-3 shrink-0" />
                    )}
                    <span className="truncate">{cat.label}</span>
                  </button>

                  {isOpen && (
                    <div>
                      {items.map((item) => {
                        const Icon = item.icon;
                        const isToolSelected = activeTool === item.type;
                        return (
                          <div
                            key={item.type}
                            draggable
                            onDragStart={(e) => {
                              e.dataTransfer.setData('application/x-universe-widget', item.type);
                            }}
                            onDoubleClick={() => {
                              onAddWidget(item.type);
                              setActiveTool('pointer');
                            }}
                            title={`${item.name} — ${item.hint} (Tuvale sürükleyin veya eklemek için tıklayın)`}
                            className={`group h-[23px] pl-5 pr-1.5 flex items-center justify-between gap-1.5 cursor-grab active:cursor-grabbing transition-colors ${
                              isToolSelected
                                ? 'bg-[#263547] text-[#E8ECEF]'
                                : 'text-[#C5C8D0] hover:bg-[#24262B] hover:text-[#E8ECEF]'
                            }`}
                          >
                            <button
                              type="button"
                              onClick={() => {
                                onAddWidget(item.type);
                                setActiveTool('pointer');
                              }}
                              aria-label={`${item.name} bileşenini tuvale ekle`}
                              className="flex-1 min-w-0 h-full flex items-center gap-2 text-left cursor-pointer"
                            >
                              <Icon className="w-3 h-3 text-[#9DA0A8] shrink-0" />
                              <span className="truncate text-[11.5px]">{item.name}</span>
                            </button>
                            <button
                              type="button"
                              tabIndex={-1}
                              onClick={() => {
                                onAddWidget(item.type);
                                setActiveTool('pointer');
                              }}
                              title={`${item.name} ekle`}
                              className="opacity-0 group-hover:opacity-100 p-0.5 rounded-xs text-[#9DA0A8] hover:text-white hover:bg-[#32363E] transition-opacity cursor-pointer shrink-0"
                            >
                              <Plus className="w-3 h-3" />
                            </button>
                          </div>
                        );
                      })}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        </div>

        {/* HORIZONTAL RESIZE SASH BETWEEN TOOLBOX AND PROPERTIES (+ 2D CORNER INTERSECTION HANDLE) */}
        <div
          role="separator"
          aria-orientation="horizontal"
          aria-label="Araç kutusu ve özellikler yüksekliğini boyutlandır"
          data-active={resizingDockSplit}
          onPointerDown={(e) => {
            e.preventDefault();
            e.currentTarget.setPointerCapture(e.pointerId);
            setResizingDockSplit(true);
          }}
          onPointerMove={(e) => {
            if (!resizingDockSplit || !rightDockRef.current) return;
            const rect = rightDockRef.current.getBoundingClientRect();
            if (rect.height <= 0) return;
            const pct = ((e.clientY - rect.top) / rect.height) * 100;
            onResizeToolboxHeight(pct);
          }}
          onPointerUp={(e) => {
            if (!resizingDockSplit) return;
            e.currentTarget.releasePointerCapture(e.pointerId);
            setResizingDockSplit(false);
          }}
          className="ide-sash-h border-t border-[#2B2D30] relative"
        >
          {/* 2D Corner Resize Handle on Left Edge of Toolbox/Properties Splitter */}
          <div
            aria-label="Özellikler panelini köşeden boyutlandır"
            title="Köşeden hem genişliği hem yüksekliği boyutlandır"
            onPointerDown={(e) => {
              e.stopPropagation();
              e.preventDefault();
              e.currentTarget.setPointerCapture(e.pointerId);
              dockDragRef.current = {
                startX: e.clientX,
                startW: rightDockWidth,
              };
              setResizingDockCorner(true);
            }}
            onPointerMove={(e) => {
              if (!resizingDockCorner || !rightDockRef.current) return;
              const deltaX = dockDragRef.current.startX - e.clientX;
              onResizeRightDock(dockDragRef.current.startW + deltaX);
              const rect = rightDockRef.current.getBoundingClientRect();
              if (rect.height > 0) {
                const pct = ((e.clientY - rect.top) / rect.height) * 100;
                onResizeToolboxHeight(pct);
              }
            }}
            onPointerUp={(e) => {
              if (!resizingDockCorner) return;
              e.currentTarget.releasePointerCapture(e.pointerId);
              setResizingDockCorner(false);
            }}
            className="w-3 h-3 -left-1.5 -top-1 absolute cursor-nesw-resize z-40"
          />
        </div>

        {/* BOTTOM HALF: WINFORMS 2-COLUMN PROPERTIES & EVENTS GRID */}
        <div className="flex-1 flex flex-col min-h-0 bg-[#1B1C1E]">
          <div className="h-7 px-2.5 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between text-[11.5px] font-medium text-[#D4D6DC] shrink-0">
            <span>Özellikler (Properties)</span>
            <span className="text-[10.5px] font-mono text-[#858992]">
              {selectedNode ? selectedNode.type : 'Form'}
            </span>
          </div>

          {/* WinForms Object Selector Dropdown */}
          <div className="p-1.5 border-b border-[#26282C] bg-[#1E1F22] shrink-0">
            <select
              aria-label="Özellikleri düzenlenecek bileşen"
              value={selectedNodeId || '__form__'}
              onChange={(e) =>
                onSelectNode(e.target.value === '__form__' ? null : e.target.value)
              }
              className="w-full px-1.5 py-0.5 text-[11px] font-mono bg-[#141517] border border-[#2F3238] rounded-xs text-[#E2E4E8] focus:outline-none focus:border-[#3B6EA5]"
            >
              <option value="__form__">
                {project.name} (Form / Pencere)
              </option>
              {project.document.nodes.map((n) => (
                <option key={n.id} value={n.id}>
                  {n.id} · {n.type}
                </option>
              ))}
            </select>
          </div>

          {/* WinForms Compact Action Toolbar: Categorized | A-Z | Properties | Events (⚡) | Go to Code | Delete */}
          <div className="h-7 px-1.5 bg-[#1B1C1E] border-b border-[#2B2D30] flex items-center justify-between gap-1 shrink-0">
            <div className="flex items-center gap-0.5">
              <button
                type="button"
                aria-label="Kategorili görünüm"
                title="Kategorili"
                onClick={() => setPropSortMode('categorized')}
                className={`p-1 rounded-xs transition-colors cursor-pointer ${
                  propSortMode === 'categorized' && propViewTab === 'properties'
                    ? 'bg-[#2B313A] text-[#E2E4E8]'
                    : 'text-[#8F939B] hover:text-[#DCDFE6]'
                }`}
              >
                <ListTree className="w-3.5 h-3.5" />
              </button>
              <button
                type="button"
                aria-label="Alfabetik görünüm (A-Z)"
                title="Alfabetik (A-Z)"
                onClick={() => setPropSortMode('alphabetical')}
                className={`p-1 rounded-xs transition-colors cursor-pointer ${
                  propSortMode === 'alphabetical' && propViewTab === 'properties'
                    ? 'bg-[#2B313A] text-[#E2E4E8]'
                    : 'text-[#8F939B] hover:text-[#DCDFE6]'
                }`}
              >
                <ArrowDownAZ className="w-3.5 h-3.5" />
              </button>

              <span className="mx-0.5 text-[#32353C]" aria-hidden="true">
                |
              </span>

              <button
                type="button"
                aria-label="Özellikler listesi"
                title="Özellikler (Properties)"
                onClick={() => {
                  setPropViewTab('properties');
                  setFocusedPropInfo({
                    title: 'Özellikler (Properties)',
                    desc: 'Seçili bileşenin veya formun görünüm, yerleşim ve davranış özellikleri.',
                  });
                }}
                className={`px-1.5 py-0.5 rounded-xs text-[10.5px] inline-flex items-center gap-1 transition-colors cursor-pointer ${
                  propViewTab === 'properties'
                    ? 'bg-[#263547] text-[#E8ECEF]'
                    : 'text-[#8F939B] hover:text-[#DCDFE6]'
                }`}
              >
                <SlidersHorizontal className="w-3 h-3" />
                Özellikler
              </button>

              <button
                type="button"
                aria-label="Olaylar (Events)"
                title="Olaylar / Sinyaller (Events)"
                onClick={() => {
                  setPropViewTab('events');
                  setFocusedPropInfo({
                    title: 'Olaylar / Sinyaller (Events)',
                    desc: 'Bileşenin Click veya Change tetikleyicisine bağlı kaynak kod fonksiyon adı.',
                  });
                }}
                className={`px-1.5 py-0.5 rounded-xs text-[10.5px] inline-flex items-center gap-1 transition-colors cursor-pointer ${
                  propViewTab === 'events'
                    ? 'bg-[#263547] text-[#E8ECEF]'
                    : 'text-[#8F939B] hover:text-[#DCDFE6]'
                }`}
              >
                <Zap className="w-3 h-3" />
                Olaylar
              </button>
            </div>

            {selectedNode && (
              <div className="flex items-center gap-0.5">
                <button
                  type="button"
                  onClick={() => onDoubleClickNode(selectedNode.id)}
                  aria-label="Seçili bileşenin kod satırına git"
                  title="Koda Git"
                  className="p-1 rounded-xs text-[#9DA0A8] hover:text-[#E2E4E8] hover:bg-[#282B31] transition-colors cursor-pointer"
                >
                  <Code2 className="w-3.5 h-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => onDeleteNode(selectedNode.id)}
                  aria-label={`${selectedNode.id} bileşenini sil`}
                  title="Bileşeni Sil"
                  className="p-1 rounded-xs text-[#9DA0A8] hover:text-[#D89696] hover:bg-[#2E2325] transition-colors cursor-pointer"
                >
                  <Trash2 className="w-3.5 h-3.5" />
                </button>
              </div>
            )}
          </div>

          {/* 2-Column Dense Property | Value Grid */}
          <div className="flex-1 overflow-y-auto text-[11px] bg-[#181818]">
            {propViewTab === 'properties' ? (
              propSortMode === 'alphabetical' ? (
                <div className="divide-y divide-[#25272B]">
                  {[...propertyRows]
                    .sort((a, b) => a.label.localeCompare(b.label))
                    .map((row) => (
                      <div
                        key={row.key}
                        onClick={() =>
                          setFocusedPropInfo({ title: row.label, desc: row.description })
                        }
                        className="h-[23px] flex items-stretch hover:bg-[#202226]"
                      >
                        <div className="w-[43%] px-2 flex items-center text-[#A8ACB5] border-r border-[#25272B] truncate shrink-0">
                          {row.label}
                        </div>
                        <div className="flex-1 min-w-0 flex items-center">{row.renderValue()}</div>
                      </div>
                    ))}
                </div>
              ) : (
                <div>
                  {groupedCategories.map((cat) => {
                    const catRows = propertyRows.filter((r) => r.category === cat);
                    if (catRows.length === 0) return null;
                    return (
                      <div key={cat}>
                        <div className="h-[21px] px-2 bg-[#202226] border-y border-[#292B30] flex items-center text-[10.5px] font-semibold text-[#9DA0A8]">
                          ▾ {cat}
                        </div>
                        <div className="divide-y divide-[#24262A]">
                          {catRows.map((row) => (
                            <div
                              key={row.key}
                              onClick={() =>
                                setFocusedPropInfo({ title: row.label, desc: row.description })
                              }
                              className="h-[23px] flex items-stretch hover:bg-[#1F2125]"
                            >
                              <div className="w-[43%] pl-3 pr-1.5 flex items-center text-[#A8ACB5] border-r border-[#24262A] truncate shrink-0">
                                {row.label}
                              </div>
                              <div className="flex-1 min-w-0 flex items-center">
                                {row.renderValue()}
                              </div>
                            </div>
                          ))}
                        </div>
                      </div>
                    );
                  })}
                </div>
              )
            ) : !selectedNode ? (
              <div className="p-3 text-[11px] text-[#858992]">
                Olay (onClick / Signal) bağlamak için tuvalden veya üst listeden bir bileşen seçin.
              </div>
            ) : (
              <div>
                <div className="h-[21px] px-2 bg-[#202226] border-b border-[#292B30] flex items-center text-[10.5px] font-semibold text-[#9DA0A8]">
                  ▾ Etkileşim Olayları (Events / Signals)
                </div>
                <div className="divide-y divide-[#24262A]">
                  <div
                    onClick={() =>
                      setFocusedPropInfo({
                        title: 'Click',
                        desc: 'Bileşene tıklandığında tetiklenecek fonksiyon adı (Çift tıklayarak koda gidebilirsiniz).',
                      })
                    }
                    className="h-[24px] flex items-stretch hover:bg-[#1F2125]"
                  >
                    <div className="w-[40%] pl-3 pr-1.5 flex items-center text-[#A8ACB5] border-r border-[#24262A] truncate shrink-0">
                      Click
                    </div>
                    <div className="flex-1 min-w-0 flex items-center pr-1">
                      <input
                        aria-label="Click olay fonksiyonu"
                        type="text"
                        value={selectedNode.events.click || ''}
                        placeholder={`on_${selectedNode.id}_click`}
                        onChange={(e) =>
                          onUpdateNode(selectedNode.id, (prev) => ({
                            ...prev,
                            events: { ...prev.events, click: e.target.value || undefined },
                          }))
                        }
                        className="flex-1 min-w-0 px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
                      />
                      <button
                        type="button"
                        onClick={() => onDoubleClickNode(selectedNode.id)}
                        aria-label="Click olay fonksiyonuna git"
                        title="Koddaki fonksiyona git"
                        className="px-1 text-[#8A99AD] hover:text-[#E2E4E8] cursor-pointer"
                      >
                        →
                      </button>
                    </div>
                  </div>

                  <div
                    onClick={() =>
                      setFocusedPropInfo({
                        title: 'Change',
                        desc: 'Değer değiştiğinde (TextChanged / CheckedChanged) çalışacak fonksiyon adı.',
                      })
                    }
                    className="h-[24px] flex items-stretch hover:bg-[#1F2125]"
                  >
                    <div className="w-[40%] pl-3 pr-1.5 flex items-center text-[#A8ACB5] border-r border-[#24262A] truncate shrink-0">
                      Change
                    </div>
                    <div className="flex-1 min-w-0 flex items-center pr-1">
                      <input
                        aria-label="Change olay fonksiyonu"
                        type="text"
                        value={selectedNode.events.change || ''}
                        placeholder={`on_${selectedNode.id}_change`}
                        onChange={(e) =>
                          onUpdateNode(selectedNode.id, (prev) => ({
                            ...prev,
                            events: { ...prev.events, change: e.target.value || undefined },
                          }))
                        }
                        className="flex-1 min-w-0 px-1.5 h-full bg-transparent font-mono text-[#E2E4E8] focus:bg-[#141517] focus:outline-none"
                      />
                      <button
                        type="button"
                        onClick={() => onDoubleClickNode(selectedNode.id)}
                        aria-label="Change olay fonksiyonuna git"
                        title="Koddaki fonksiyona git"
                        className="px-1 text-[#8A99AD] hover:text-[#E2E4E8] cursor-pointer"
                      >
                        →
                      </button>
                    </div>
                  </div>
                </div>
              </div>
            )}
          </div>

          {/* WinForms Property Description Footer Box */}
          <div className="h-12 px-2 py-1 bg-[#1E1F22] border-t border-[#2B2D30] text-[10.5px] overflow-hidden shrink-0">
            <div className="font-semibold text-[#D4D6DC] truncate">{focusedPropInfo.title}</div>
            <div className="text-[#858992] leading-tight line-clamp-2">{focusedPropInfo.desc}</div>
          </div>
        </div>
      </aside>
      </>
      )}
    </div>
  );
};

function renderVisualWidget(
  node: VisualNode,
  isLive: boolean,
  onTriggerLiveEvent: (node: VisualNode, eventType: 'click' | 'change', detail?: string) => void
) {
  const textAlign = node.properties.align || 'left';
  const justifyClass =
    textAlign === 'center'
      ? 'justify-center text-center'
      : textAlign === 'right'
        ? 'justify-end text-right'
        : 'justify-start text-left';

  const commonStyle: React.CSSProperties = {
    width: '100%',
    height: '100%',
    borderRadius: node.properties.borderRadius,
    fontSize: node.properties.fontSize,
    color: node.properties.textColor,
    textAlign,
  };

  switch (node.type) {
    case 'Heading':
      return (
        <div
          style={commonStyle}
          className={`flex items-center font-semibold tracking-tight truncate ${justifyClass}`}
        >
          {node.text}
        </div>
      );
    case 'Label':
      return (
        <div style={commonStyle} className={`flex items-center truncate ${justifyClass}`}>
          {node.text}
        </div>
      );
    case 'Button':
      return (
        <button
          type="button"
          disabled={isLive && !node.enabled}
          onClick={() => {
            if (isLive && node.enabled) onTriggerLiveEvent(node, 'click');
          }}
          style={{
            ...commonStyle,
            backgroundColor: node.properties.background,
          }}
          className={`font-medium shadow-xs flex items-center px-3 transition-opacity hover:opacity-95 truncate cursor-pointer ${
            node.properties.align ? justifyClass : 'justify-center text-center'
          }`}
        >
          {node.text}
        </button>
      );
    case 'TextInput':
      return (
        <input
          key={`${node.id}-${isLive ? 'live' : 'design'}`}
          type="text"
          readOnly={!isLive || !node.enabled}
          value={isLive ? undefined : node.text}
          defaultValue={isLive ? node.text : undefined}
          placeholder={node.properties.placeholder}
          onChange={(e) => {
            if (isLive && node.enabled) onTriggerLiveEvent(node, 'change', e.target.value);
          }}
          style={{
            ...commonStyle,
            backgroundColor: node.properties.background,
            borderColor: node.properties.borderColor || '#343842',
          }}
          className="px-2.5 border focus:outline-none"
        />
      );
    case 'CheckBox':
      return (
        <label
          style={commonStyle}
          className="flex items-center gap-2 cursor-pointer select-none"
        >
          <input
            key={`${node.id}-${isLive ? 'live' : 'design'}`}
            type="checkbox"
            checked={isLive ? undefined : Boolean(node.properties.checked)}
            defaultChecked={isLive ? Boolean(node.properties.checked) : undefined}
            disabled={!isLive || !node.enabled}
            onChange={(e) => {
              if (isLive && node.enabled)
                onTriggerLiveEvent(node, 'change', String(e.target.checked));
            }}
            className="w-3.5 h-3.5 rounded-xs accent-[#3B6EA5]"
          />
          <span className="truncate">{node.text}</span>
        </label>
      );
    case 'Slider':
      return (
        <div style={commonStyle} className="flex flex-col justify-center gap-1">
          <div className="flex items-center justify-between text-[11px]">
            <span className="truncate">{node.text}</span>
            <span className="font-mono">{node.properties.sliderValue ?? 65}%</span>
          </div>
          <input
            key={`${node.id}-${isLive ? 'live' : 'design'}`}
            type="range"
            min={0}
            max={100}
            value={isLive ? undefined : (node.properties.sliderValue ?? 65)}
            defaultValue={isLive ? (node.properties.sliderValue ?? 65) : undefined}
            disabled={!isLive || !node.enabled}
            onChange={(e) => {
              if (isLive && node.enabled) onTriggerLiveEvent(node, 'change', e.target.value);
            }}
            className="w-full accent-[#3B6EA5]"
          />
        </div>
      );
    case 'Select':
      return (
        <select
          disabled={!isLive || !node.enabled}
          style={{
            ...commonStyle,
            backgroundColor: node.properties.background,
            borderColor: node.properties.borderColor || '#343842',
          }}
          className="px-2.5 border"
        >
          {(node.properties.options || [node.text]).map((opt) => (
            <option key={opt} value={opt}>
              {opt}
            </option>
          ))}
        </select>
      );
    case 'ListView': {
      const items = node.text.split(',').map((s) => s.trim());
      return (
        <div
          style={{
            ...commonStyle,
            backgroundColor: node.properties.background,
            borderColor: node.properties.borderColor || '#2E323B',
          }}
          className="border divide-y divide-[#282B33] overflow-hidden"
        >
          {items.map((it, i) => (
            <div key={i} className="px-2.5 py-1 text-xs truncate">
              {it}
            </div>
          ))}
        </div>
      );
    }
    case 'Card':
    default:
      return (
        <div
          style={{
            ...commonStyle,
            backgroundColor: node.properties.background,
            borderColor: node.properties.borderColor || '#2E323B',
          }}
          className={`px-3 py-2 border flex items-center ${justifyClass}`}
        >
          <span className="leading-snug">{node.text}</span>
        </div>
      );
  }
}
