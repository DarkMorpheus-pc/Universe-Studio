import React, { useState } from 'react';
import {
  ChevronDown,
  Download,
  FolderOpen,
  FolderPlus,
  Hammer,
  Home,
  Play,
  Redo2,
  Save,
  Settings,
  Undo2,
} from 'lucide-react';
import { ActiveProject } from '../types/ide';

interface IdeTopToolbarProps {
  project: ActiveProject;
  canUndo: boolean;
  canRedo: boolean;
  onUndo: () => void;
  onRedo: () => void;
  onSaveCheckpoint: () => void;
  onBuildProject: () => void;
  onRunProject: () => void;
  onOpenNewProjectWizard: () => void;
  onOpenFolder?: () => void;
  onOpenWelcomeWorkloads: () => void;
  onOpenSettings: () => void;
}

export const IdeTopToolbar: React.FC<IdeTopToolbarProps> = ({
  project,
  canUndo,
  canRedo,
  onUndo,
  onRedo,
  onSaveCheckpoint,
  onBuildProject,
  onRunProject,
  onOpenNewProjectWizard,
  onOpenFolder,
  onOpenWelcomeWorkloads,
  onOpenSettings,
}) => {
  const [buildProfile, setBuildProfile] = useState<'Debug' | 'Release'>('Debug');

  return (
    <header className="h-10 px-3 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between gap-3 shrink-0 select-none overflow-hidden">
      {/* Left: Brand + Calm Monochrome Menu Actions */}
      <div className="flex items-center gap-2 shrink-0">
        <button
          type="button"
          onClick={onOpenWelcomeWorkloads}
          title="Hoş Geldiniz ve Dil Seçimi Ekranına Dön"
          className="flex items-center gap-2 text-left hover:opacity-90 transition-opacity shrink-0 cursor-pointer"
        >
          <img
            src="/assets/universe-logo.png"
            alt="Universe Motion Studio logosu"
            className="w-5 h-5 object-contain shrink-0"
          />
          <span className="text-xs font-semibold text-[#E2E4E8] whitespace-nowrap">
            Universe Motion Studio
          </span>
        </button>

        <span className="text-[#34373D] shrink-0" aria-hidden="true">
          |
        </span>

        <nav aria-label="IDE üst menüsü" className="hidden md:flex items-center gap-0.5 text-xs shrink-0">
          <button
            type="button"
            onClick={onOpenNewProjectWizard}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-sm text-[#B8BCC4] hover:text-[#E2E4E8] hover:bg-[#2B2D31] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            <FolderPlus className="w-3.5 h-3.5 text-[#9DA0A8]" />
            Yeni Proje
          </button>

          {onOpenFolder && (
            <button
              type="button"
              onClick={onOpenFolder}
              className="inline-flex items-center gap-1 px-2 py-1 rounded-sm text-[#B8BCC4] hover:text-[#E2E4E8] hover:bg-[#2B2D31] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            >
              <FolderOpen className="w-3.5 h-3.5 text-[#9DA0A8]" />
              Klasör Aç
            </button>
          )}

          <button
            type="button"
            onClick={onOpenWelcomeWorkloads}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-sm text-[#B8BCC4] hover:text-[#E2E4E8] hover:bg-[#2B2D31] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            <Download className="w-3.5 h-3.5 text-[#9DA0A8]" />
            Diller &amp; SDK
          </button>

          <button
            type="button"
            onClick={onSaveCheckpoint}
            className="inline-flex items-center gap-1 px-2 py-1 rounded-sm text-[#B8BCC4] hover:text-[#E2E4E8] hover:bg-[#2B2D31] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            <Save className="w-3.5 h-3.5 text-[#9DA0A8]" />
            Kaydet &amp; Checkpoint
          </button>
        </nav>
      </div>

      {/* Center: Project Context + Shared Undo/Redo */}
      <div className="flex-1 flex items-center justify-center gap-2 min-w-0 overflow-hidden px-1">
        <div className="hidden lg:flex items-center gap-1.5 text-xs text-[#9DA0A8] min-w-0 overflow-hidden">
          <span className="font-medium text-[#D4D6DC] truncate">{project.name}</span>
          <span className="text-[#5C6068] hidden 2xl:inline shrink-0" aria-hidden="true">
            /
          </span>
          <span className="whitespace-nowrap truncate hidden 2xl:inline">{project.template.stageBadge}</span>
        </div>

        <div className="flex items-center gap-0.5 bg-[#18191B] p-0.5 rounded-sm border border-[#2B2D30] shrink-0">
          <button
            type="button"
            disabled={!canUndo}
            onClick={onUndo}
            aria-label="Geri Al (Kod ve Tasarım Ortak Geçmişi)"
            title="Geri Al (Undo)"
            className="p-1 rounded-sm text-[#9DA0A8] hover:text-[#E2E4E8] hover:bg-[#282A2E] disabled:opacity-30 transition-colors cursor-pointer"
          >
            <Undo2 className="w-3.5 h-3.5" />
          </button>
          <button
            type="button"
            disabled={!canRedo}
            onClick={onRedo}
            aria-label="Yinele (Kod ve Tasarım Ortak Geçmişi)"
            title="Yinele (Redo)"
            className="p-1 rounded-sm text-[#9DA0A8] hover:text-[#E2E4E8] hover:bg-[#282A2E] disabled:opacity-30 transition-colors cursor-pointer"
          >
            <Redo2 className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {/* Right: Android Studio / Visual Studio Calm Build Profile, Build, Run & Settings */}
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
          title="Ayarlar (Yazı Tipi ve Görünüm)"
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
  );
};
