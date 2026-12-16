import React, { useEffect, useRef, useState } from 'react';
import {
  ChevronDown,
  Hammer,
  Home,
  Play,
  Redo2,
  Search,
  Settings,
  Undo2,
  X,
} from 'lucide-react';
import { ActiveProject } from '../types/ide';

export type IdeThemeId = 'blaze-dark' | 'vscode-dark' | 'android-darcula' | 'midnight-obsidian';

interface MenuEntry {
  type?: 'item' | 'divider';
  label?: string;
  shortcut?: string;
  disabled?: boolean;
  active?: boolean;
  onClick?: () => void;
}

interface IdeTopToolbarProps {
  project: ActiveProject;
  canUndo: boolean;
  canRedo: boolean;
  designerMode: 'design' | 'blueprint' | 'live';
  activeTheme: IdeThemeId;
  onChangeTheme: (theme: IdeThemeId) => void;
  onChangeDesignerMode: (mode: 'design' | 'blueprint' | 'live') => void;
  onUndo: () => void;
  onRedo: () => void;
  onSaveCheckpoint: () => void;
  onBuildProject: () => void;
  onRunProject: () => void;
  onOpenNewProjectWizard: () => void;
  onOpenFolder?: () => void;
  onOpenWelcomeWorkloads: () => void;
  onOpenSettings: () => void;
  onOpenCommandPalette: (mode: 'commands' | 'files') => void;
  onSelectBottomTab: (tab: 'output' | 'terminal' | 'lsp' | 'tools') => void;
  onClearNodeSelection: () => void;
}

const THEME_LABELS: Array<{ id: IdeThemeId; label: string }> = [
  { id: 'blaze-dark', label: 'Tema: Blaze Dark (Varsayılan)' },
  { id: 'vscode-dark', label: 'Tema: VS Code Dark+' },
  { id: 'android-darcula', label: 'Tema: Android Darcula' },
  { id: 'midnight-obsidian', label: 'Tema: Midnight Obsidian' },
];

export const IdeTopToolbar: React.FC<IdeTopToolbarProps> = ({
  project,
  canUndo,
  canRedo,
  designerMode,
  activeTheme,
  onChangeTheme,
  onChangeDesignerMode,
  onUndo,
  onRedo,
  onSaveCheckpoint,
  onBuildProject,
  onRunProject,
  onOpenNewProjectWizard,
  onOpenFolder,
  onOpenWelcomeWorkloads,
  onOpenSettings,
  onOpenCommandPalette,
  onSelectBottomTab,
  onClearNodeSelection,
}) => {
  const [buildProfile, setBuildProfile] = useState<'Debug' | 'Release'>('Debug');
  const [openMenu, setOpenMenu] = useState<string | null>(null);
  const [showAbout, setShowAbout] = useState(false);
  const navRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!openMenu) return;
    const onDocClick = (e: MouseEvent) => {
      if (navRef.current && !navRef.current.contains(e.target as Node)) {
        setOpenMenu(null);
      }
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpenMenu(null);
    };
    document.addEventListener('mousedown', onDocClick);
    window.addEventListener('keydown', onKey);
    return () => {
      document.removeEventListener('mousedown', onDocClick);
      window.removeEventListener('keydown', onKey);
    };
  }, [openMenu]);

  const menus: Array<{ id: string; label: string; items: MenuEntry[] }> = [
    {
      id: 'file',
      label: 'Dosya',
      items: [
        { label: 'Yeni Proje...', shortcut: 'Ctrl+Shift+N', onClick: onOpenNewProjectWizard },
        ...(onOpenFolder
          ? [{ label: 'Klasör Aç...', shortcut: 'Ctrl+O', onClick: onOpenFolder }]
          : []),
        { type: 'divider' },
        { label: 'Kaydet & Git Checkpoint', shortcut: 'Ctrl+S', onClick: onSaveCheckpoint },
        { type: 'divider' },
        { label: 'Ayarlar', shortcut: 'Ctrl+,', onClick: onOpenSettings },
        { label: 'Diller & SDK Kurulumu', onClick: onOpenWelcomeWorkloads },
      ],
    },
    {
      id: 'edit',
      label: 'Düzenle',
      items: [
        { label: 'Geri Al', shortcut: 'Ctrl+Z', disabled: !canUndo, onClick: onUndo },
        { label: 'Yinele', shortcut: 'Ctrl+Y', disabled: !canRedo, onClick: onRedo },
        { type: 'divider' },
        {
          label: 'Komut Paletinde Ara',
          shortcut: 'Ctrl+Shift+P',
          onClick: () => onOpenCommandPalette('commands'),
        },
        {
          label: 'Dosya Aç / Ara',
          shortcut: 'Ctrl+P',
          onClick: () => onOpenCommandPalette('files'),
        },
      ],
    },
    {
      id: 'selection',
      label: 'Seçim',
      items: [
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
        { label: 'Çıktı Konsolu', onClick: () => onSelectBottomTab('output') },
        { label: 'Terminal', onClick: () => onSelectBottomTab('terminal') },
        { label: 'Araçlar, GDB & Eklentiler', onClick: () => onSelectBottomTab('tools') },
        { label: 'LSP & AST Analizi', onClick: () => onSelectBottomTab('lsp') },
        { type: 'divider' },
        ...THEME_LABELS.map((t) => ({
          label: t.label,
          active: activeTheme === t.id,
          onClick: () => onChangeTheme(t.id),
        })),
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
        { label: 'Hoş Geldiniz Ekranı', onClick: onOpenWelcomeWorkloads },
      ],
    },
    {
      id: 'run',
      label: 'Çalıştır',
      items: [
        { label: 'Projeyi Derle', shortcut: 'Ctrl+Shift+B', onClick: onBuildProject },
        { label: 'Canlı Ön İzleme / Çalıştır', shortcut: 'F5', onClick: onRunProject },
        { type: 'divider' },
        {
          label: 'Hata Ayıklama (GDB) & Araç Zinciri',
          onClick: () => onSelectBottomTab('tools'),
        },
      ],
    },
    {
      id: 'terminal',
      label: 'Terminal',
      items: [
        { label: 'Terminal Sekmesini Aç', onClick: () => onSelectBottomTab('terminal') },
        { label: 'Araç Zinciri Derleme Görevi', onClick: () => onSelectBottomTab('tools') },
      ],
    },
    {
      id: 'help',
      label: 'Yardım',
      items: [
        { label: 'Hoş Geldiniz', onClick: onOpenWelcomeWorkloads },
        {
          label: 'Tüm Komutları Göster',
          shortcut: 'Ctrl+Shift+P',
          onClick: () => onOpenCommandPalette('commands'),
        },
        { type: 'divider' },
        { label: 'Hakkında & MIT Lisansı', onClick: () => setShowAbout(true) },
      ],
    },
  ];

  return (
    <>
      <header className="h-10 px-2.5 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between gap-2 shrink-0 select-none relative z-40">
        {/* Left: Logo + VS Code Inspired Dropdown Menu Bar */}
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
                  onClick={() => setOpenMenu((cur) => (cur === m.id ? null : m.id))}
                  onMouseEnter={() => {
                    if (openMenu) setOpenMenu(m.id);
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
                    className="absolute left-0 top-full mt-0.5 min-w-[235px] py-1 bg-[#1F2126] border border-[#353942] rounded-md shadow-2xl z-50"
                  >
                    {m.items.map((item, idx) =>
                      item.type === 'divider' ? (
                        <div key={`div-${idx}`} className="my-1 border-t border-[#2E3138]" />
                      ) : (
                        <button
                          key={item.label}
                          type="button"
                          role="menuitem"
                          disabled={item.disabled}
                          onClick={() => {
                            setOpenMenu(null);
                            item.onClick?.();
                          }}
                          className="w-full px-3 py-1.5 text-left text-[11.5px] flex items-center justify-between gap-4 text-[#D2D6DE] hover:bg-[#2B5B84] hover:text-white disabled:opacity-40 cursor-pointer"
                        >
                          <span className="truncate">
                            {item.active ? '✓ ' : ''}
                            {item.label}
                          </span>
                          {item.shortcut && (
                            <span className="text-[10px] font-mono opacity-70 shrink-0">
                              {item.shortcut}
                            </span>
                          )}
                        </button>
                      )
                    )}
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
            onClick={() => onOpenCommandPalette('commands')}
            title="Komut Paleti (Ctrl+Shift+P) veya Dosya Ara (Ctrl+P)"
            className="flex items-center gap-2 max-w-[340px] w-full h-6.5 px-2.5 rounded-sm bg-[#16171A] hover:bg-[#1A1C20] border border-[#2E3138] text-[11px] text-[#8F939B] transition-colors cursor-pointer min-w-0"
          >
            <Search className="w-3 h-3 shrink-0 text-[#7C818C]" />
            <span className="truncate text-[#C8CCD4] font-medium">{project.name}</span>
            <span className="hidden lg:inline truncate text-[#7A7F8A]">
              — Komut veya dosya ara
            </span>
            <span className="ml-auto hidden sm:inline text-[10px] font-mono text-[#6F747D] shrink-0">
              Ctrl+Shift+P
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

        {/* Right: Android Studio Build Profile, Build, Run & Settings */}
        <div className="flex items-center gap-1.5 shrink-0">
          <div className="relative hidden sm:flex items-center shrink-0">
            <select
              aria-label="Derleme profili"
              title={`Derleme profili (${project.template.platform})`}
              value={buildProfile}
              onChange={(e) => setBuildProfile(e.target.value as 'Debug' | 'Release')}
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
            className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-sm bg-[#25272B] hover:bg-[#2E3036] border border-[#33363D] text-xs font-medium text-[#D4D6DC] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            <Hammer className="w-3.5 h-3.5 text-[#9DA0A8]" />
            Derle
          </button>

          <button
            type="button"
            onClick={onRunProject}
            className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-sm bg-[#25272B] hover:bg-[#2E3036] border border-[#33363D] text-xs font-medium text-[#E2E4E8] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            <Play className="w-3.5 h-3.5 text-[#65A372]" />
            Çalıştır
          </button>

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
