import React, { useEffect, useRef, useState } from 'react';
import {
  ChevronDown,
  ChevronRight,
  Globe,
  Hammer,
  Home,
  MonitorPlay,
  Play,
  Redo2,
  Search,
  Settings,
  TerminalSquare,
  Undo2,
  X,
} from 'lucide-react';
import { RecentProjectEntry } from '../engine/tauriBridge';
import { ActiveProject } from '../types/ide';
import { PaletteMode } from './CommandPaletteModal';
import { LeftSidebarTab } from './LeftCodePane';

export type IdeThemeId = 'blaze-dark' | 'vscode-dark' | 'android-darcula' | 'midnight-obsidian';

interface MenuEntry {
  type?: 'item' | 'divider';
  label?: string;
  shortcut?: string;
  disabled?: boolean;
  active?: boolean;
  onClick?: () => void;
  submenu?: MenuEntry[];
}

interface IdeTopToolbarProps {
  project: ActiveProject;
  activeFilePath: string;
  recentProjects: RecentProjectEntry[];
  canUndo: boolean;
  canRedo: boolean;
  autoSave: boolean;
  wordWrap: boolean;
  showMinimap: boolean;
  showRightDesigner: boolean;
  showBottomPanel: boolean;
  designerMode: 'design' | 'blueprint' | 'live';
  activeTheme: IdeThemeId;
  buildProfile: 'Debug' | 'Release';
  onChangeBuildProfile: (profile: 'Debug' | 'Release') => void;
  onToggleAutoSave: () => void;
  onToggleWordWrap: () => void;
  onToggleMinimap: () => void;
  onToggleRightDesigner: () => void;
  onToggleBottomPanel: () => void;
  onAdjustFontSize: (delta: number) => void;
  onChangeTheme: (theme: IdeThemeId) => void;
  onChangeDesignerMode: (mode: 'design' | 'blueprint' | 'live') => void;
  onUndo: () => void;
  onRedo: () => void;
  onSaveActiveFile: () => void;
  onSaveFileAs: () => void;
  onSaveAllFiles: () => void;
  onRevertFile: () => void;
  onCloseActiveEditor: () => void;
  onNewFile: () => void;
  onOpenExternalFile: () => void;
  onOpenRecentProject: (rootPath: string) => void;
  onSaveCheckpoint: () => void;
  onBuildProject: () => void;
  onRunTests: () => void;
  onSmartRunProject: () => void;
  onOpenInSystemBrowser: () => void;
  onRunInIdeLivePreview: () => void;
  onRunActiveFileInTerminal: () => void;
  onNewTerminalSession: () => void;
  onTriggerEditorAction: (action: string) => void;
  onOpenLeftSidebar: (tab: LeftSidebarTab, replaceMode?: boolean) => void;
  onToggleLeftSidebar: () => void;
  onToggleSymbolOutline: () => void;
  onOpenNewProjectWizard: () => void;
  onOpenFolder?: () => void;
  onOpenWelcomeWorkloads: () => void;
  onOpenSettings: () => void;
  onOpenCommandPalette: (mode: PaletteMode) => void;
  onSelectBottomTab: (tab: 'output' | 'terminal' | 'lsp' | 'tools') => void;
  onClearNodeSelection: () => void;
  onQuitApp: () => void;
}

const THEME_LABELS: Array<{ id: IdeThemeId; label: string }> = [
  { id: 'blaze-dark', label: 'Blaze Dark (Varsayılan)' },
  { id: 'vscode-dark', label: 'VS Code Dark+' },
  { id: 'android-darcula', label: 'Android Darcula' },
  { id: 'midnight-obsidian', label: 'Midnight Obsidian' },
];

const SHORTCUT_REFERENCE: Array<{ keys: string; desc: string }> = [
  { keys: 'Ctrl+Shift+P', desc: 'Komut Paletini Aç' },
  { keys: 'Ctrl+P', desc: 'Hızlı Dosya Aç (Quick Open)' },
  { keys: 'Ctrl+Shift+O', desc: 'Editördeki Sembole Git (@)' },
  { keys: 'Ctrl+G', desc: 'Satır Numarasına Git (:)' },
  { keys: 'Ctrl+S', desc: 'Aktif Dosyayı Kaydet' },
  { keys: 'Ctrl+Shift+S', desc: 'Farklı Kaydet (Save As...)' },
  { keys: 'Ctrl+N', desc: 'Yeni Dosya Oluştur' },
  { keys: 'Ctrl+O', desc: 'Diskten Dosya Aç' },
  { keys: 'Ctrl+F / Ctrl+H', desc: 'Editörde Bul / Değiştir' },
  { keys: 'Ctrl+Shift+F', desc: 'Tüm Dosyalarda Ara ve Değiştir' },
  { keys: 'Ctrl+Shift+X', desc: 'Eklenti Marketini Aç' },
  { keys: 'Alt+Z', desc: 'Sözcük Kaydırma (Word Wrap) Aç/Kapa' },
  { keys: 'F5', desc: 'Akıllı Çalıştır (Tarayıcı / Terminal / Canlı)' },
  { keys: 'Ctrl+F5', desc: 'Sistem Web Tarayıcısında Aç (HTTP Sunucu)' },
  { keys: 'Ctrl+Shift+B', desc: 'Araç Zinciri ile Projeyi Derle' },
  { keys: 'Ctrl+,', desc: 'IDE Ayarlarını Aç' },
];

export const IdeTopToolbar: React.FC<IdeTopToolbarProps> = ({
  project,
  activeFilePath,
  recentProjects,
  canUndo,
  canRedo,
  autoSave,
  wordWrap,
  showMinimap,
  showRightDesigner,
  showBottomPanel,
  designerMode,
  activeTheme,
  buildProfile,
  onChangeBuildProfile,
  onToggleAutoSave,
  onToggleWordWrap,
  onToggleMinimap,
  onToggleRightDesigner,
  onToggleBottomPanel,
  onAdjustFontSize,
  onChangeTheme,
  onChangeDesignerMode,
  onUndo,
  onRedo,
  onSaveActiveFile,
  onSaveFileAs,
  onSaveAllFiles,
  onRevertFile,
  onCloseActiveEditor,
  onNewFile,
  onOpenExternalFile,
  onOpenRecentProject,
  onSaveCheckpoint,
  onBuildProject,
  onRunTests,
  onSmartRunProject,
  onOpenInSystemBrowser,
  onRunInIdeLivePreview,
  onRunActiveFileInTerminal,
  onNewTerminalSession,
  onTriggerEditorAction,
  onOpenLeftSidebar,
  onToggleLeftSidebar,
  onToggleSymbolOutline,
  onOpenNewProjectWizard,
  onOpenFolder,
  onOpenWelcomeWorkloads,
  onOpenSettings,
  onOpenCommandPalette,
  onSelectBottomTab,
  onClearNodeSelection,
  onQuitApp,
}) => {
  const [openMenu, setOpenMenu] = useState<string | null>(null);
  const [hoveredSubmenu, setHoveredSubmenu] = useState<string | null>(null);
  const [runDropdownOpen, setRunDropdownOpen] = useState(false);
  const [showAbout, setShowAbout] = useState(false);
  const [showShortcuts, setShowShortcuts] = useState(false);
  const [showProcessExplorer, setShowProcessExplorer] = useState(false);

  const navRef = useRef<HTMLDivElement>(null);
  const runMenuRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!openMenu && !runDropdownOpen) return;
    const onDocClick = (e: MouseEvent) => {
      if (navRef.current && !navRef.current.contains(e.target as Node)) {
        setOpenMenu(null);
        setHoveredSubmenu(null);
      }
      if (runMenuRef.current && !runMenuRef.current.contains(e.target as Node)) {
        setRunDropdownOpen(false);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpenMenu(null);
        setHoveredSubmenu(null);
        setRunDropdownOpen(false);
      }
    };
    document.addEventListener('mousedown', onDocClick);
    window.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDocClick);
      window.removeEventListener('keydown', onKey);
    };
  }, [openMenu, runDropdownOpen]);

  const toggleFullscreen = () => {
    if (!document.fullscreenElement) {
      void document.documentElement.requestFullscreen?.().catch(() => {});
    } else {
      void document.exitFullscreen?.().catch(() => {});
    }
  };

  const isHtmlOrWeb =
    activeFilePath.toLowerCase().endsWith('.html') ||
    activeFilePath.toLowerCase().endsWith('.htm') ||
    project.template.framework === 'html-css-ts';

  const menus: Array<{ id: string; label: string; items: MenuEntry[] }> = [
    {
      id: 'file',
      label: 'Dosya',
      items: [
        { label: 'Yeni Dosya...', shortcut: 'Ctrl+N', onClick: onNewFile },
        { label: 'Yeni Proje...', shortcut: 'Ctrl+Shift+N', onClick: onOpenNewProjectWizard },
        { type: 'divider' },
        { label: 'Dosya Aç...', shortcut: 'Ctrl+O', onClick: onOpenExternalFile },
        ...(onOpenFolder
          ? [{ label: 'Klasör Aç...', shortcut: 'Ctrl+K Ctrl+O', onClick: onOpenFolder }]
          : []),
        {
          label: 'Son Açılan Projeler',
          submenu:
            recentProjects.length > 0
              ? recentProjects.slice(0, 8).map((rp) => ({
                  label: `${rp.name} (${rp.path})`,
                  onClick: () => onOpenRecentProject(rp.path),
                }))
              : [{ label: 'Kayıtlı son proje yok', disabled: true }],
        },
        { type: 'divider' },
        { label: 'Kaydet', shortcut: 'Ctrl+S', onClick: onSaveActiveFile },
        { label: 'Farklı Kaydet...', shortcut: 'Ctrl+Shift+S', onClick: onSaveFileAs },
        { label: 'Tümünü Kaydet', shortcut: 'Ctrl+K S', onClick: onSaveAllFiles },
        {
          label: 'Kaydetme Noktası Oluştur (Git Checkpoint)',
          onClick: onSaveCheckpoint,
        },
        { type: 'divider' },
        {
          label: 'Otomatik Kaydet (Auto Save)',
          active: autoSave,
          onClick: onToggleAutoSave,
        },
        {
          label: 'Tercihler',
          submenu: [
            { label: 'Ayarlar', shortcut: 'Ctrl+,', onClick: onOpenSettings },
            {
              label: 'Eklentiler',
              shortcut: 'Ctrl+Shift+X',
              onClick: () => onOpenLeftSidebar('extensions'),
            },
            {
              label: 'Klavye Kısayolları',
              shortcut: 'Ctrl+K Ctrl+S',
              onClick: () => setShowShortcuts(true),
            },
            { type: 'divider' },
            ...THEME_LABELS.map((t) => ({
              label: `Tema: ${t.label}`,
              active: activeTheme === t.id,
              onClick: () => onChangeTheme(t.id),
            })),
          ],
        },
        { type: 'divider' },
        { label: 'Dosyayı Diskteki Haline Döndür (Revert)', onClick: onRevertFile },
        { label: 'Editörü Kapat', shortcut: 'Ctrl+W', onClick: onCloseActiveEditor },
        { label: 'Projeyi Kapat (Başlangıç Ekranı)', onClick: onOpenWelcomeWorkloads },
        { type: 'divider' },
        { label: 'Çıkış', shortcut: 'Ctrl+Q', onClick: onQuitApp },
      ],
    },
    {
      id: 'edit',
      label: 'Düzenle',
      items: [
        {
          label: 'Geri Al',
          shortcut: 'Ctrl+Z',
          onClick: () => {
            onTriggerEditorAction('undo');
            if (canUndo) onUndo();
          },
        },
        {
          label: 'Yinele',
          shortcut: 'Ctrl+Y',
          onClick: () => {
            onTriggerEditorAction('redo');
            if (canRedo) onRedo();
          },
        },
        { type: 'divider' },
        { label: 'Kes', shortcut: 'Ctrl+X', onClick: () => onTriggerEditorAction('cut') },
        { label: 'Kopyala', shortcut: 'Ctrl+C', onClick: () => onTriggerEditorAction('copy') },
        { label: 'Yapıştır', shortcut: 'Ctrl+V', onClick: () => onTriggerEditorAction('paste') },
        { type: 'divider' },
        { label: 'Bul', shortcut: 'Ctrl+F', onClick: () => onTriggerEditorAction('actions.find') },
        {
          label: 'Değiştir',
          shortcut: 'Ctrl+H',
          onClick: () => onTriggerEditorAction('editor.action.startFindReplaceAction'),
        },
        {
          label: 'Dosyalarda Bul',
          shortcut: 'Ctrl+Shift+F',
          onClick: () => onOpenLeftSidebar('search', false),
        },
        {
          label: 'Dosyalarda Değiştir',
          shortcut: 'Ctrl+Shift+H',
          onClick: () => onOpenLeftSidebar('search', true),
        },
        { type: 'divider' },
        {
          label: 'Satır Yorumunu Aç/Kapa',
          shortcut: 'Ctrl+/',
          onClick: () => onTriggerEditorAction('editor.action.commentLine'),
        },
        {
          label: 'Blok Yorumunu Aç/Kapa',
          shortcut: 'Shift+Alt+A',
          onClick: () => onTriggerEditorAction('editor.action.blockComment'),
        },
        {
          label: 'Belgeyi Biçimlendir',
          shortcut: 'Shift+Alt+F',
          onClick: () => onTriggerEditorAction('editor.action.formatDocument'),
        },
      ],
    },
    {
      id: 'selection',
      label: 'Seçim',
      items: [
        {
          label: 'Tümünü Seç',
          shortcut: 'Ctrl+A',
          onClick: () => onTriggerEditorAction('selectAll'),
        },
        {
          label: 'Seçimi Genişlet',
          shortcut: 'Shift+Alt+→',
          onClick: () => onTriggerEditorAction('editor.action.smartSelect.expand'),
        },
        {
          label: 'Seçimi Daralt',
          shortcut: 'Shift+Alt+←',
          onClick: () => onTriggerEditorAction('editor.action.smartSelect.shrink'),
        },
        { type: 'divider' },
        {
          label: 'Satırı Yukarı Kopyala',
          shortcut: 'Shift+Alt+↑',
          onClick: () => onTriggerEditorAction('editor.action.copyLinesUpAction'),
        },
        {
          label: 'Satırı Aşağı Kopyala',
          shortcut: 'Shift+Alt+↓',
          onClick: () => onTriggerEditorAction('editor.action.copyLinesDownAction'),
        },
        {
          label: 'Satırı Yukarı Taşı',
          shortcut: 'Alt+↑',
          onClick: () => onTriggerEditorAction('editor.action.moveLinesUpAction'),
        },
        {
          label: 'Satırı Aşağı Taşı',
          shortcut: 'Alt+↓',
          onClick: () => onTriggerEditorAction('editor.action.moveLinesDownAction'),
        },
        {
          label: 'Seçimi Çoğalt',
          onClick: () => onTriggerEditorAction('editor.action.duplicateSelection'),
        },
        { type: 'divider' },
        {
          label: 'Üste İmleç Ekle',
          shortcut: 'Ctrl+Alt+↑',
          onClick: () => onTriggerEditorAction('editor.action.insertCursorAbove'),
        },
        {
          label: 'Alta İmleç Ekle',
          shortcut: 'Ctrl+Alt+↓',
          onClick: () => onTriggerEditorAction('editor.action.insertCursorBelow'),
        },
        {
          label: 'Satır Sonlarına İmleç Ekle',
          shortcut: 'Shift+Alt+I',
          onClick: () => onTriggerEditorAction('editor.action.insertCursorAtEndOfEachLineSelected'),
        },
        {
          label: 'Sonraki Eşleşmeyi Seç',
          shortcut: 'Ctrl+D',
          onClick: () => onTriggerEditorAction('editor.action.addSelectionToNextFindMatch'),
        },
        {
          label: 'Tüm Eşleşmeleri Seç',
          shortcut: 'Ctrl+Shift+L',
          onClick: () => onTriggerEditorAction('editor.action.selectHighlights'),
        },
        { type: 'divider' },
        {
          label: 'Görsel Bileşen Seçimini Temizle',
          shortcut: 'Esc',
          onClick: onClearNodeSelection,
        },
      ],
    },
    {
      id: 'view',
      label: 'Görünüm',
      items: [
        {
          label: 'Komut Paleti...',
          shortcut: 'Ctrl+Shift+P',
          onClick: () => onOpenCommandPalette('commands'),
        },
        { type: 'divider' },
        {
          label: 'Görünüm & Paneller',
          submenu: [
            { label: 'Tam Ekran', shortcut: 'F11', onClick: toggleFullscreen },
            {
              label: 'Sol Kenar Çubuğunu Göster/Gizle',
              shortcut: 'Ctrl+B',
              onClick: onToggleLeftSidebar,
            },
            {
              label: 'Sağ Görsel Tasarımcıyı Göster',
              active: showRightDesigner,
              onClick: onToggleRightDesigner,
            },
            {
              label: 'Alt Paneli (Terminal / BlazeAI) Göster',
              active: showBottomPanel,
              onClick: onToggleBottomPanel,
            },
            { type: 'divider' },
            {
              label: 'Kod Mini Haritası (Minimap)',
              active: showMinimap,
              onClick: onToggleMinimap,
            },
            { label: 'Editör Yazı Tipini Büyüt', shortcut: 'Ctrl+=', onClick: () => onAdjustFontSize(1) },
            { label: 'Editör Yazı Tipini Küçült', shortcut: 'Ctrl+-', onClick: () => onAdjustFontSize(-1) },
          ],
        },
        {
          label: 'Renk Teması',
          submenu: THEME_LABELS.map((t) => ({
            label: t.label,
            active: activeTheme === t.id,
            onClick: () => onChangeTheme(t.id),
          })),
        },
        { type: 'divider' },
        {
          label: 'Gezgin (Explorer)',
          shortcut: 'Ctrl+Shift+E',
          onClick: () => onOpenLeftSidebar('explorer'),
        },
        {
          label: 'Dosyalarda Ara (Search)',
          shortcut: 'Ctrl+Shift+F',
          onClick: () => onOpenLeftSidebar('search', false),
        },
        {
          label: 'Kaynak Kontrolü & Checkpoints',
          shortcut: 'Ctrl+Shift+G',
          onClick: () => onOpenLeftSidebar('checkpoints'),
        },
        {
          label: 'Çalıştır ve Hata Ayıkla (GDB)',
          shortcut: 'Ctrl+Shift+D',
          onClick: () => onSelectBottomTab('tools'),
        },
        {
          label: 'Eklentiler (Extensions)',
          shortcut: 'Ctrl+Shift+X',
          onClick: () => onOpenLeftSidebar('extensions'),
        },
        {
          label: 'Görsel Bileşen Ağacı',
          onClick: () => onOpenLeftSidebar('schema'),
        },
        { type: 'divider' },
        {
          label: 'Tasarım Modu',
          active: designerMode === 'design',
          onClick: () => onChangeDesignerMode('design'),
        },
        {
          label: 'Blueprint Modu',
          active: designerMode === 'blueprint',
          onClick: () => onChangeDesignerMode('blueprint'),
        },
        {
          label: 'Canlı Ön İzleme Modu',
          active: designerMode === 'live',
          onClick: () => onChangeDesignerMode('live'),
        },
        { type: 'divider' },
        { label: 'Çıktı Konsolu', shortcut: 'Ctrl+K Ctrl+H', onClick: () => onSelectBottomTab('output') },
        { label: 'Terminal', shortcut: 'Ctrl+`', onClick: () => onSelectBottomTab('terminal') },
        { label: 'LSP & Sorunlar', shortcut: 'Ctrl+Shift+M', onClick: () => onSelectBottomTab('lsp') },
        { type: 'divider' },
        {
          label: 'Sözcük Kaydırma (Word Wrap)',
          shortcut: 'Alt+Z',
          active: wordWrap,
          onClick: onToggleWordWrap,
        },
      ],
    },
    {
      id: 'go',
      label: 'Git',
      items: [
        {
          label: 'Dosyaya Git...',
          shortcut: 'Ctrl+P',
          onClick: () => onOpenCommandPalette('files'),
        },
        {
          label: 'Editördeki Sembole Git...',
          shortcut: 'Ctrl+Shift+O',
          onClick: () => onOpenCommandPalette('symbols'),
        },
        {
          label: 'AST Sembol Anahattı Çekmecesi',
          onClick: onToggleSymbolOutline,
        },
        { type: 'divider' },
        {
          label: 'Tanıma Git (Go to Definition)',
          shortcut: 'F12',
          onClick: () => onTriggerEditorAction('editor.action.revealDefinition'),
        },
        {
          label: 'Referanslara Git',
          shortcut: 'Shift+F12',
          onClick: () => onTriggerEditorAction('editor.action.goToReferences'),
        },
        { type: 'divider' },
        {
          label: 'Satır / Sütuna Git...',
          shortcut: 'Ctrl+G',
          onClick: () => onOpenCommandPalette('line'),
        },
        {
          label: 'Eşleşen Paranteze Git',
          shortcut: 'Ctrl+Shift+\\',
          onClick: () => onTriggerEditorAction('editor.action.jumpToBracket'),
        },
        { type: 'divider' },
        {
          label: 'Sonraki Sorun / Hata',
          shortcut: 'F8',
          onClick: () => onTriggerEditorAction('editor.action.marker.next'),
        },
        {
          label: 'Önceki Sorun / Hata',
          shortcut: 'Shift+F8',
          onClick: () => onTriggerEditorAction('editor.action.marker.prev'),
        },
      ],
    },
    {
      id: 'run',
      label: 'Çalıştır',
      items: [
        {
          label: isHtmlOrWeb
            ? 'Akıllı Çalıştır (Web Tarayıcısında Aç)'
            : 'Akıllı Çalıştır (Otomatik Algıla)',
          shortcut: 'F5',
          onClick: onSmartRunProject,
        },
        {
          label: 'Sistem Web Tarayıcısında Aç (HTTP Sunucu)',
          shortcut: 'Ctrl+F5',
          onClick: onOpenInSystemBrowser,
        },
        {
          label: 'IDE İçi Canlı Ön İzlemede Başlat',
          onClick: onRunInIdeLivePreview,
        },
        {
          label: 'Aktif Dosyayı Terminalde Çalıştır',
          onClick: onRunActiveFileInTerminal,
        },
        { type: 'divider' },
        { label: 'Projeyi Derle (Build)', shortcut: 'Ctrl+Shift+B', onClick: onBuildProject },
        { label: 'Proje Testlerini Çalıştır', onClick: onRunTests },
        { type: 'divider' },
        {
          label: 'GDB Hata Ayıklama Oturumu & Kesme Noktaları',
          onClick: () => onSelectBottomTab('tools'),
        },
      ],
    },
    {
      id: 'terminal',
      label: 'Terminal',
      items: [
        {
          label: 'Yeni Terminal Oturumu',
          shortcut: 'Ctrl+Shift+`',
          onClick: onNewTerminalSession,
        },
        { label: 'Terminal Panelini Göster', onClick: () => onSelectBottomTab('terminal') },
        { type: 'divider' },
        { label: 'Derleme Görevini Çalıştır...', shortcut: 'Ctrl+Shift+B', onClick: onBuildProject },
        { label: 'Test Görevini Çalıştır...', onClick: onRunTests },
        { label: 'Aktif Dosyayı Terminalde Çalıştır', onClick: onRunActiveFileInTerminal },
        {
          label: 'Seçili Metni Terminalde Çalıştır',
          onClick: () => {
            onSelectBottomTab('terminal');
            onTriggerEditorAction('runSelectedInTerminal');
          },
        },
      ],
    },
    {
      id: 'help',
      label: 'Yardım',
      items: [
        { label: 'Hoş Geldiniz & Diller / SDK', onClick: onOpenWelcomeWorkloads },
        {
          label: 'Tüm Komutları Göster',
          shortcut: 'Ctrl+Shift+P',
          onClick: () => onOpenCommandPalette('commands'),
        },
        {
          label: 'Klavye Kısayolları Referansı',
          shortcut: 'Ctrl+K Ctrl+S',
          onClick: () => setShowShortcuts(true),
        },
        { type: 'divider' },
        {
          label: 'Çalışma Alanı & Süreç Gezgini',
          onClick: () => setShowProcessExplorer(true),
        },
        { label: 'Hakkında & MIT Lisansı', onClick: () => setShowAbout(true) },
      ],
    },
  ];

  return (
    <>
      <header className="h-10 px-2.5 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between gap-2 shrink-0 select-none relative z-40">
        {/* Left: Logo + Rich VS Code Dropdown Menu Bar */}
        <div ref={navRef} className="flex items-center gap-1.5 shrink-0">
          <button
            type="button"
            onClick={onOpenWelcomeWorkloads}
            title="Hoş Geldiniz ve Dil Seçimi Ekranına Dön"
            className="flex items-center gap-1.5 text-left hover:opacity-90 transition-opacity shrink-0 cursor-pointer pr-1"
          >
            <img
              src="/assets/universe-logo.png"
              alt="Universe Motion Studio logosu"
              className="w-5 h-5 object-contain shrink-0"
            />
            <span className="text-xs font-semibold text-[#E2E4E8] whitespace-nowrap hidden xl:inline">
              Universe Motion Studio
            </span>
          </button>

          <nav aria-label="IDE üst menüsü" className="hidden md:flex items-center gap-0.5 text-[11.5px] shrink-0">
            {menus.map((m) => (
              <div key={m.id} className="relative">
                <button
                  type="button"
                  data-testid={`top-menu-${m.id}`}
                  onClick={() => {
                    setOpenMenu((cur) => (cur === m.id ? null : m.id));
                    setHoveredSubmenu(null);
                  }}
                  onMouseEnter={() => {
                    if (openMenu && openMenu !== m.id) {
                      setOpenMenu(m.id);
                      setHoveredSubmenu(null);
                    }
                  }}
                  className={`px-2 py-1 rounded-sm transition-colors whitespace-nowrap cursor-pointer ${
                    openMenu === m.id
                      ? 'bg-[#2E323A] text-[#FFFFFF]'
                      : 'text-[#B8BCC4] hover:text-[#E2E4E8] hover:bg-[#2B2D31]'
                  }`}
                >
                  {m.label}
                </button>

                {openMenu === m.id && (
                  <div
                    role="menu"
                    data-testid={`top-dropdown-${m.id}`}
                    className="absolute left-0 top-full mt-0.5 min-w-[265px] py-1 bg-[#1F2126] border border-[#353942] rounded-md shadow-2xl z-50"
                  >
                    {m.items.map((item, idx) => {
                      if (item.type === 'divider') {
                        return <div key={`div-${idx}`} className="my-1 border-t border-[#2E3138]" />;
                      }
                      const hasSub = Boolean(item.submenu && item.submenu.length > 0);
                      const subKey = `${m.id}-${idx}`;
                      return (
                        <div
                          key={item.label}
                          onMouseEnter={() => setHoveredSubmenu(hasSub ? subKey : null)}
                          className="relative"
                        >
                          <button
                            type="button"
                            role="menuitem"
                            disabled={item.disabled}
                            onClick={() => {
                              if (hasSub) {
                                setHoveredSubmenu((cur) => (cur === subKey ? null : subKey));
                                return;
                              }
                              setOpenMenu(null);
                              setHoveredSubmenu(null);
                              item.onClick?.();
                            }}
                            className="w-full px-3 py-1.5 text-left text-[11.5px] flex items-center justify-between gap-4 text-[#D2D6DE] hover:bg-[#2B5B84] hover:text-white disabled:opacity-40 cursor-pointer"
                          >
                            <span className="truncate">
                              {item.active ? '✓ ' : ''}
                              {item.label}
                            </span>
                            {hasSub ? (
                              <ChevronRight className="w-3.5 h-3.5 opacity-75 shrink-0" />
                            ) : item.shortcut ? (
                              <span className="text-[10px] font-mono opacity-70 shrink-0">
                                {item.shortcut}
                              </span>
                            ) : null}
                          </button>

                          {hasSub && hoveredSubmenu === subKey && (
                            <div
                              role="menu"
                              className="absolute left-full top-0 ml-0.5 min-w-[240px] max-w-[340px] py-1 bg-[#1F2126] border border-[#353942] rounded-md shadow-2xl z-50"
                            >
                              {item.submenu!.map((sub, sIdx) =>
                                sub.type === 'divider' ? (
                                  <div
                                    key={`sdiv-${sIdx}`}
                                    className="my-1 border-t border-[#2E3138]"
                                  />
                                ) : (
                                  <button
                                    key={`${sub.label}-${sIdx}`}
                                    type="button"
                                    role="menuitem"
                                    disabled={sub.disabled}
                                    onClick={() => {
                                      setOpenMenu(null);
                                      setHoveredSubmenu(null);
                                      sub.onClick?.();
                                    }}
                                    className="w-full px-3 py-1.5 text-left text-[11.5px] flex items-center justify-between gap-3 text-[#D2D6DE] hover:bg-[#2B5B84] hover:text-white disabled:opacity-40 cursor-pointer"
                                  >
                                    <span className="truncate">
                                      {sub.active ? '✓ ' : ''}
                                      {sub.label}
                                    </span>
                                    {sub.shortcut && (
                                      <span className="text-[10px] font-mono opacity-70 shrink-0">
                                        {sub.shortcut}
                                      </span>
                                    )}
                                  </button>
                                )
                              )}
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}
              </div>
            ))}
          </nav>
        </div>

        {/* Center: VS Code Command Palette Search Pill + Shared Undo/Redo */}
        <div className="flex-1 flex items-center justify-center gap-2 min-w-0 px-1">
          <button
            type="button"
            data-testid="top-command-search"
            onClick={() => onOpenCommandPalette('files')}
            title="Dosya Ara (Ctrl+P) veya '>' Komut Paleti (Ctrl+Shift+P)"
            className="flex items-center gap-2 max-w-[360px] w-full h-6.5 px-2.5 rounded-sm bg-[#16171A] hover:bg-[#1A1C20] border border-[#2E3138] text-[11px] text-[#8F939B] transition-colors cursor-pointer min-w-0"
          >
            <Search className="w-3 h-3 shrink-0 text-[#7C818C]" />
            <span className="truncate text-[#C8CCD4] font-medium">{project.name}</span>
            <span className="hidden lg:inline truncate text-[#7A7F8A]">
              — Dosya, @sembol veya &gt;komut
            </span>
            <span className="ml-auto hidden sm:inline text-[10px] font-mono text-[#6F747D] shrink-0">
              Ctrl+P
            </span>
          </button>

          <div className="flex items-center gap-0.5 bg-[#18191B] p-0.5 rounded-sm border border-[#2B2D30] shrink-0">
            <button
              type="button"
              disabled={!canUndo}
              onClick={onUndo}
              aria-label="Geri Al (Kod ve Tasarım Ortak Geçmişi)"
              title="Geri Al (Ctrl+Z)"
              className="p-1 rounded-sm text-[#9DA0A8] hover:text-[#E2E4E8] hover:bg-[#282A2E] disabled:opacity-30 transition-colors cursor-pointer"
            >
              <Undo2 className="w-3.5 h-3.5" />
            </button>
            <button
              type="button"
              disabled={!canRedo}
              onClick={onRedo}
              aria-label="Yinele (Kod ve Tasarım Ortak Geçmişi)"
              title="Yinele (Ctrl+Y)"
              className="p-1 rounded-sm text-[#9DA0A8] hover:text-[#E2E4E8] hover:bg-[#282A2E] disabled:opacity-30 transition-colors cursor-pointer"
            >
              <Redo2 className="w-3.5 h-3.5" />
            </button>
          </div>
        </div>

        {/* Right: Android Studio Build Profile, Build, Split Smart-Run Button & Settings */}
        <div className="flex items-center gap-1.5 shrink-0">
          <div className="relative hidden sm:flex items-center shrink-0">
            <select
              aria-label="Derleme profili"
              title={`Derleme profili (${project.template.platform})`}
              value={buildProfile}
              onChange={(e) => onChangeBuildProfile(e.target.value as 'Debug' | 'Release')}
              className="appearance-none h-7 pl-2.5 pr-6 text-xs bg-[#18191B] border border-[#2F3136] rounded-sm text-[#CCCCCC] whitespace-nowrap cursor-pointer focus:outline-none focus:border-[#3B6EA5]"
            >
              <option value="Debug">Debug</option>
              <option value="Release">Release</option>
            </select>
            <ChevronDown className="w-3 h-3 text-[#8A8E96] pointer-events-none absolute right-1.5" />
          </div>

          <button
            type="button"
            onClick={onBuildProject}
            title="Projeyi Derle (Ctrl+Shift+B)"
            className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-sm bg-[#25272B] hover:bg-[#2E3036] border border-[#33363D] text-xs font-medium text-[#D4D6DC] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            <Hammer className="w-3.5 h-3.5 text-[#9DA0A8]" />
            Derle
          </button>

          {/* Split Smart-Run Button (Auto Web Browser for HTML / Terminal for Scripts / Live Preview) */}
          <div ref={runMenuRef} className="relative inline-flex items-center shrink-0">
            <button
              type="button"
              data-testid="top-smart-run-btn"
              onClick={onSmartRunProject}
              title={
                isHtmlOrWeb
                  ? 'Çalıştır: HTML/Web dosyasını varsayılan web tarayıcısında açar (F5)'
                  : 'Çalıştır: Aktif dosyayı / projeyi başlatır (F5)'
              }
              className="inline-flex items-center gap-1.5 pl-2.5 pr-2 py-1 rounded-l-sm bg-[#25272B] hover:bg-[#2E3036] border border-[#33363D] text-xs font-medium text-[#E2E4E8] transition-colors whitespace-nowrap cursor-pointer"
            >
              {isHtmlOrWeb ? (
                <Globe className="w-3.5 h-3.5 text-[#58A6FF]" />
              ) : (
                <Play className="w-3.5 h-3.5 text-[#65A372]" />
              )}
              Çalıştır
            </button>
            <button
              type="button"
              data-testid="top-run-mode-chevron"
              aria-label="Çalıştırma hedefini seçin"
              onClick={() => setRunDropdownOpen((v) => !v)}
              className="px-1 py-1 rounded-r-sm bg-[#25272B] hover:bg-[#2E3036] border-y border-r border-[#33363D] text-[#9DA0A8] hover:text-white transition-colors cursor-pointer"
            >
              <ChevronDown className="w-3.5 h-3.5" />
            </button>

            {runDropdownOpen && (
              <div
                role="menu"
                data-testid="top-run-dropdown"
                className="absolute right-0 top-full mt-1 w-68 py-1 bg-[#1F2126] border border-[#353942] rounded-md shadow-2xl z-50 text-[11.5px]"
              >
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setRunDropdownOpen(false);
                    onOpenInSystemBrowser();
                  }}
                  className="w-full px-3 py-1.5 text-left flex items-center gap-2 text-[#D2D6DE] hover:bg-[#2B5B84] hover:text-white cursor-pointer"
                >
                  <Globe className="w-3.5 h-3.5 text-[#58A6FF] shrink-0" />
                  <span>Sistem Web Tarayıcısında Aç (HTTP)</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setRunDropdownOpen(false);
                    onRunInIdeLivePreview();
                  }}
                  className="w-full px-3 py-1.5 text-left flex items-center gap-2 text-[#D2D6DE] hover:bg-[#2B5B84] hover:text-white cursor-pointer"
                >
                  <MonitorPlay className="w-3.5 h-3.5 text-[#65A372] shrink-0" />
                  <span>IDE İçi Canlı Ön İzleme</span>
                </button>
                <button
                  type="button"
                  role="menuitem"
                  onClick={() => {
                    setRunDropdownOpen(false);
                    onRunActiveFileInTerminal();
                  }}
                  className="w-full px-3 py-1.5 text-left flex items-center gap-2 text-[#D2D6DE] hover:bg-[#2B5B84] hover:text-white cursor-pointer"
                >
                  <TerminalSquare className="w-3.5 h-3.5 text-[#D6B4FC] shrink-0" />
                  <span>Aktif Dosyayı Terminalde Çalıştır</span>
                </button>
              </div>
            )}
          </div>

          <button
            type="button"
            onClick={onOpenSettings}
            aria-label="IDE Ayarları"
            title="Ayarlar (Ctrl+,)"
            className="p-1.5 rounded-sm text-[#9DA0A8] hover:text-[#E2E4E8] hover:bg-[#2B2D31] transition-colors cursor-pointer"
          >
            <Settings className="w-3.5 h-3.5" />
          </button>

          <button
            type="button"
            onClick={onOpenWelcomeWorkloads}
            aria-label="Başlangıç ekranı"
            title="Başlangıç Ekranı"
            className="p-1.5 rounded-sm text-[#9DA0A8] hover:text-[#E2E4E8] hover:bg-[#2B2D31] transition-colors cursor-pointer"
          >
            <Home className="w-3.5 h-3.5" />
          </button>
        </div>
      </header>

      {showShortcuts && (
        <div
          onClick={() => setShowShortcuts(false)}
          className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
        >
          <div
            role="dialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-lg bg-[#1F2126] border border-[#353942] rounded-md shadow-2xl overflow-hidden text-xs text-[#C8CCD4]"
          >
            <div className="px-4 py-2.5 bg-[#18191D] border-b border-[#2E3138] flex items-center justify-between">
              <span className="text-sm font-semibold text-[#E2E4E8]">
                Klavye Kısayolları Referansı
              </span>
              <button
                type="button"
                onClick={() => setShowShortcuts(false)}
                className="p-1 text-[#8F939B] hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="p-3 max-h-96 overflow-y-auto divide-y divide-[#2A2D34]">
              {SHORTCUT_REFERENCE.map((s) => (
                <div key={s.keys} className="py-1.5 flex items-center justify-between gap-3">
                  <span className="text-[#D2D6DE]">{s.desc}</span>
                  <kbd className="px-2 py-0.5 rounded bg-[#141518] border border-[#32353D] font-mono text-[10.5px] text-[#9CDCFE]">
                    {s.keys}
                  </kbd>
                </div>
              ))}
            </div>
          </div>
        </div>
      )}

      {showProcessExplorer && (
        <div
          onClick={() => setShowProcessExplorer(false)}
          className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
        >
          <div
            role="dialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-lg bg-[#1F2126] border border-[#353942] rounded-md shadow-2xl p-4 space-y-2 text-xs text-[#C8CCD4]"
          >
            <div className="flex items-center justify-between">
              <span className="text-sm font-semibold text-[#E2E4E8]">
                Çalışma Alanı &amp; Süreç Gezgini
              </span>
              <button
                type="button"
                onClick={() => setShowProcessExplorer(false)}
                className="p-1 text-[#8F939B] hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <div className="space-y-1 font-mono text-[11px] bg-[#141518] p-2.5 rounded border border-[#2A2D34]">
              <div>Proje: {project.name}</div>
              <div>Çerçeve: {project.template.framework}</div>
              <div>Disk Kökü: {project.diskRootPath || '(Bellek içi oturum)'}</div>
              <div>Aktif Dosya: {activeFilePath}</div>
              <div>Açık Dosya Sayısı: {project.files.length}</div>
              <div>Görsel Bileşen Sayısı: {project.document.nodes.length}</div>
              <div>Otomatik Kaydet: {autoSave ? 'Açık' : 'Kapalı'}</div>
              <div>Tema: {activeTheme}</div>
            </div>
          </div>
        </div>
      )}

      {showAbout && (
        <div
          onClick={() => setShowAbout(false)}
          className="fixed inset-0 z-50 bg-black/60 flex items-center justify-center p-4"
        >
          <div
            role="dialog"
            aria-modal="true"
            onClick={(e) => e.stopPropagation()}
            className="w-full max-w-md bg-[#1F2126] border border-[#353942] rounded-md shadow-2xl p-4 space-y-2.5 text-xs text-[#C8CCD4]"
          >
            <div className="flex items-center justify-between">
              <span className="text-sm font-semibold text-[#E2E4E8]">
                Universe Motion Studio v0.1.0
              </span>
              <button
                type="button"
                onClick={() => setShowAbout(false)}
                className="p-1 text-[#8F939B] hover:text-white cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <p className="text-[#9DA1AA] leading-relaxed">
              BlazeOS yerli geliştirme ortamı — Rust + Tauri 2 + Monaco Editor + Tree-sitter +
              LSP (rust-analyzer &amp; TypeScript) + GDB/MI + BlazeAI Motion (Persephone, Stolas, Köz).
            </p>
            <div className="pt-1 border-t border-[#2E3138] text-[11px] text-[#858A94] font-mono">
              Lisans: MIT · github.com/DarkMorpheus-pc/Universe-Studio
            </div>
          </div>
        </div>
      )}
    </>
  );
};
