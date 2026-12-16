import React, { useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowRight,
  Check,
  CheckCircle2,
  Code2,
  Download,
  FolderOpen,
  HardDrive,
  Monitor,
  Plus,
  Search,
  Settings,
  Smartphone,
} from 'lucide-react';
import { ProjectTemplate, WorkloadItem } from '../types/ide';
import { PROJECT_TEMPLATES } from '../engine/ideData';
import { RecentProjectEntry } from '../engine/tauriBridge';

interface WelcomeAndInstallerProps {
  workloads: WorkloadItem[];
  onToggleWorkload: (workloadId: string) => void;
  onToggleDependency: (workloadId: string, depId: string) => void;
  onInstallMissing: (workloadIds?: string[]) => void;
  isInstalling: boolean;
  installProgress: number;
  installStatusText: string;
  onOpenWizard: (preselectedTemplate?: ProjectTemplate) => void;
  onQuickOpenProject: (template: ProjectTemplate, projectName: string) => void;
  onOpenDiskProject?: (rootPath?: string) => void;
  recentDiskProjects?: RecentProjectEntry[];
  hasActiveProject: boolean;
  onReturnToIde: () => void;
  onOpenSettings: () => void;
}

type WelcomeTab = 'welcome' | 'workloads' | 'components';

export const WelcomeAndInstaller: React.FC<WelcomeAndInstallerProps> = ({
  workloads,
  onToggleWorkload,
  onToggleDependency,
  onInstallMissing,
  isInstalling,
  installProgress,
  installStatusText,
  onOpenWizard,
  onQuickOpenProject,
  onOpenDiskProject,
  recentDiskProjects = [],
  hasActiveProject,
  onReturnToIde,
  onOpenSettings,
}) => {
  const [activeTab, setActiveTab] = useState<WelcomeTab>('workloads');
  const [focusedWorkloadId, setFocusedWorkloadId] = useState<string>(workloads[2]?.id || workloads[0].id);
  const [componentQuery, setComponentQuery] = useState('');

  const focusedWorkload = useMemo(
    () => workloads.find((w) => w.id === focusedWorkloadId) || workloads[0],
    [workloads, focusedWorkloadId]
  );

  const missingSummary = useMemo(() => {
    let missingCount = 0;
    let totalSizeMb = 0;
    for (const wl of workloads) {
      if (!wl.selected) continue;
      for (const dep of wl.dependencies) {
        if (!dep.installed) {
          missingCount++;
          totalSizeMb += dep.sizeMb;
        }
      }
    }
    return {
      missingCount,
      totalGb: (totalSizeMb / 1024).toFixed(2),
      totalSizeMb,
    };
  }, [workloads]);

  const stages = [
    {
      key: 'stage1-web' as const,
      title: '1. Aşama · Web Designer (HTML/DOM & CSS Gerçek Zamanlı Ön İzleme)',
      icon: Code2,
    },
    {
      key: 'stage2-desktop' as const,
      title: '2. Aşama · Desktop Designer (BlazeOS Linux GTK4, Qt6, Slint, egui, WinForms/WPF)',
      icon: Monitor,
    },
    {
      key: 'stage3-mobile' as const,
      title: '3. Aşama · Mobile Designer (Android XML, Jetpack Compose & Flutter)',
      icon: Smartphone,
    },
  ];

  const recentProjects = [
    {
      name: 'BlazeAuthPortal',
      path: '~/Projects/BlazeAuthPortal',
      frameworkLabel: 'React + TypeScript · Web Designer',
      template: PROJECT_TEMPLATES[0],
    },
    {
      name: 'SolarSettingsGTK',
      path: '~/Projects/SolarSettingsGTK',
      frameworkLabel: 'Rust + GTK4 / Libadwaita · Desktop Designer',
      template: PROJECT_TEMPLATES.find((t) => t.framework === 'rust-gtk4') || PROJECT_TEMPLATES[3],
    },
    {
      name: 'WinFormsControlPanel',
      path: '~/Projects/WinFormsControlPanel',
      frameworkLabel: 'C# Windows Forms · Desktop Designer',
      template: PROJECT_TEMPLATES.find((t) => t.framework === 'csharp-winforms') || PROJECT_TEMPLATES[7],
    },
    {
      name: 'MotionMobileCompose',
      path: '~/Projects/MotionMobileCompose',
      frameworkLabel: 'Kotlin Jetpack Compose · Mobile Designer',
      template: PROJECT_TEMPLATES.find((t) => t.framework === 'kotlin-compose') || PROJECT_TEMPLATES[8],
    },
  ];

  const allDependencies = useMemo(() => {
    const list: Array<{ workload: WorkloadItem; dep: WorkloadItem['dependencies'][number] }> = [];
    for (const wl of workloads) {
      for (const dep of wl.dependencies) {
        const q = componentQuery.trim().toLowerCase();
        if (
          !q ||
          dep.name.toLowerCase().includes(q) ||
          dep.description.toLowerCase().includes(q) ||
          wl.title.toLowerCase().includes(q)
        ) {
          list.push({ workload: wl, dep });
        }
      }
    }
    return list;
  }, [workloads, componentQuery]);

  return (
    <div className="h-screen overflow-hidden bg-[#181818] text-[#CCCCCC] flex flex-col">
      {/* Top Bar Contract: Brand Wordmark | Concise Single-Line Nav Tabs | Primary Action */}
      <header className="flex items-center justify-between gap-6 px-6 h-12 bg-[#1E1F22] border-b border-[#2B2D30] shrink-0">
        <div className="flex items-center gap-2.5 shrink-0">
          <img
            src="/assets/universe-logo.png"
            alt="Universe Motion Studio logosu"
            className="w-6 h-6 object-contain shrink-0"
          />
          <span className="text-sm font-semibold tracking-tight text-[#E2E4E8] whitespace-nowrap shrink-0">
            Universe Motion Studio
          </span>
        </div>

        <nav aria-label="Başlangıç görünümü" className="flex items-center gap-6 text-xs">
          <button
            type="button"
            onClick={() => setActiveTab('welcome')}
            className={`py-3.5 border-b-2 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              activeTab === 'welcome'
                ? 'border-[#4D78A8] text-[#E2E4E8] font-medium'
                : 'border-transparent text-[#8F939B] hover:text-[#D4D6DC]'
            }`}
          >
            Hoş Geldiniz
          </button>
          <button
            type="button"
            onClick={() => setActiveTab('workloads')}
            className={`py-3.5 border-b-2 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              activeTab === 'workloads'
                ? 'border-[#4D78A8] text-[#E2E4E8] font-medium'
                : 'border-transparent text-[#8F939B] hover:text-[#D4D6DC]'
            }`}
          >
            İş Yükleri &amp; Dil Seçimi
          </button>
          <button
            type="button"
            onClick={() => setActiveTab('components')}
            className={`py-3.5 border-b-2 transition-colors whitespace-nowrap shrink-0 cursor-pointer ${
              activeTab === 'components'
                ? 'border-[#4D78A8] text-[#E2E4E8] font-medium'
                : 'border-transparent text-[#8F939B] hover:text-[#D4D6DC]'
            }`}
          >
            Bireysel SDK &amp; LSP
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            className="py-3.5 border-b-2 border-transparent text-[#8F939B] hover:text-[#D4D6DC] transition-colors whitespace-nowrap shrink-0 cursor-pointer inline-flex items-center gap-1"
          >
            <Settings className="w-3.5 h-3.5" />
            Ayarlar
          </button>
          {hasActiveProject && (
            <button
              type="button"
              onClick={onReturnToIde}
              className="py-3.5 border-b-2 border-transparent text-[#8F939B] hover:text-[#D4D6DC] transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            >
              Editöre Dön
            </button>
          )}
        </nav>

        <div className="flex items-center shrink-0">
          <button
            type="button"
            onClick={() => onOpenWizard()}
            className="inline-flex items-center gap-1.5 px-3.5 py-1.5 text-xs font-medium text-[#E8ECEF] bg-[#2B5B84] hover:bg-[#336996] rounded transition-colors whitespace-nowrap shrink-0 cursor-pointer"
          >
            <Plus className="w-3.5 h-3.5" />
            Yeni Proje Oluştur
          </button>
        </div>
      </header>

      {/* TAB 1: WELCOME SCREEN */}
      {activeTab === 'welcome' && (
        <main className="flex-1 min-h-0 overflow-y-auto max-w-6xl w-full mx-auto px-6 py-8 grid grid-cols-1 lg:grid-cols-12 gap-8">
          <section className="lg:col-span-7 flex flex-col justify-between space-y-6">
            <div className="space-y-2.5">
              <p className="text-xs text-[#8A8E96]">
                BlazeOS Yerel Geliştirme Ortamı · Tauri 2 + Rust + Monaco + BlazeAI
              </p>
              <h1 className="text-2xl font-semibold text-[#E2E4E8] tracking-tight">
                Kod, görsel sürükle-bırak tasarım ve yerel BlazeAI tek çalışma alanında.
              </h1>
              <p className="text-sm text-[#9DA1AA] leading-relaxed max-w-2xl">
                Visual Studio WinForms ve Android Studio tasarım kolaylığını Web (HTML/CSS/React/Vue), Masaüstü
                (GTK4/Libadwaita, Qt6, Slint, egui, C#) ve Mobil (Compose, XML, Flutter) projelerine taşıyın.
              </p>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              <button
                type="button"
                onClick={() => onOpenWizard()}
                className="flex items-start gap-3 p-3.5 rounded bg-[#202124] hover:bg-[#26282C] border border-[#2D2F34] text-left transition-colors cursor-pointer"
              >
                <div className="w-8 h-8 rounded bg-[#282B30] text-[#B8BDC7] flex items-center justify-center shrink-0">
                  <Plus className="w-4 h-4" />
                </div>
                <div>
                  <div className="text-xs font-semibold text-[#E2E4E8]">Yeni Proje Oluştur</div>
                  <div className="text-[11.5px] text-[#8A8E96] mt-0.5">
                    Web, Rust GTK4, Slint, WinForms veya Android şablonlarından başla
                  </div>
                </div>
              </button>

              <button
                type="button"
                onClick={() => setActiveTab('workloads')}
                className="flex items-start gap-3 p-3.5 rounded bg-[#202124] hover:bg-[#26282C] border border-[#2D2F34] text-left transition-colors cursor-pointer"
              >
                <div className="w-8 h-8 rounded bg-[#282B30] text-[#B8BDC7] flex items-center justify-center shrink-0">
                  <Download className="w-4 h-4" />
                </div>
                <div>
                  <div className="text-xs font-semibold text-[#E2E4E8]">Diller &amp; SDK Kurulumu</div>
                  <div className="text-[11.5px] text-[#8A8E96] mt-0.5">
                    {missingSummary.missingCount > 0
                      ? `Seçili dillerde kurulması gereken ${missingSummary.missingCount} paket var`
                      : 'Tüm seçili iş yükleri ve dil sunucuları hazır'}
                  </div>
                </div>
              </button>
            </div>

            <div className="border border-[#2B2D30] rounded bg-[#1E1F22] divide-y divide-[#2B2D30]">
              <div className="px-4 py-2.5 flex items-center justify-between">
                <span className="text-xs font-semibold text-[#D4D6DC]">Desteklenen Görsel Tasarım Aşamaları</span>
                <span className="text-[11px] text-[#858992]">Çift Yönlü Kod &amp; UI Schema Senkronizasyonu</span>
              </div>
              <div className="p-4 grid grid-cols-1 sm:grid-cols-3 gap-4 text-xs">
                <div className="space-y-1">
                  <div className="font-semibold text-[#E2E4E8]">1. Aşama · Web Designer</div>
                  <div className="text-[#8F939B]">HTML · CSS · JS · TS · React · Vue</div>
                  <p className="text-[#777B84] leading-relaxed text-[11.5px]">
                    Gerçek zamanlı DOM ön izleme, sürükle-bırak bileşenler ve çift tıklama satır odaklama.
                  </p>
                </div>
                <div className="space-y-1">
                  <div className="font-semibold text-[#E2E4E8]">2. Aşama · Desktop Designer</div>
                  <div className="text-[#8F939B]">GTK4/Libadwaita · Qt6 · Slint · egui · WinForms</div>
                  <p className="text-[#777B84] leading-relaxed text-[11.5px]">
                    Rust ve C++/C# masaüstü arayüzleri için görsel form, Properties ve Signal/Event üretimi.
                  </p>
                </div>
                <div className="space-y-1">
                  <div className="font-semibold text-[#E2E4E8]">3. Aşama · Mobile Designer</div>
                  <div className="text-[#8F939B]">Android XML · Jetpack Compose · Flutter</div>
                  <p className="text-[#777B84] leading-relaxed text-[11.5px]">
                    Mobil ekran boyutları, responsive ön izleme ve Material 3 bileşen ağacı.
                  </p>
                </div>
              </div>
            </div>
          </section>

          <aside className="lg:col-span-5 border border-[#2B2D30] rounded bg-[#1E1F22] flex flex-col">
            <div className="px-4 py-3 border-b border-[#2B2D30] flex items-center justify-between gap-2">
              <span className="text-xs font-semibold text-[#D4D6DC]">
                {recentDiskProjects.length > 0 ? 'Son Açılan Projeler (Disk)' : 'Örnek Şablon Projeler'}
              </span>
              {onOpenDiskProject ? (
                <button
                  type="button"
                  onClick={() => onOpenDiskProject()}
                  className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded bg-[#282B30] hover:bg-[#31353C] border border-[#383C44] text-[11px] font-medium text-[#DCDFE6] transition-colors cursor-pointer"
                >
                  <FolderOpen className="w-3.5 h-3.5 text-[#88A6C7]" />
                  Klasör Aç
                </button>
              ) : (
                <FolderOpen className="w-3.5 h-3.5 text-[#8A8E96]" />
              )}
            </div>
            <div className="divide-y divide-[#2B2D30] flex-1">
              {recentDiskProjects.length > 0
                ? recentDiskProjects.map((proj) => (
                    <button
                      key={proj.path}
                      type="button"
                      onClick={() => onOpenDiskProject?.(proj.path)}
                      className="w-full px-4 py-3 text-left hover:bg-[#25272B] transition-colors flex items-center justify-between gap-3 group cursor-pointer"
                    >
                      <div className="min-w-0">
                        <div className="text-xs font-semibold text-[#E2E4E8] truncate">{proj.name}</div>
                        <div className="text-[11.5px] text-[#8F939B] mt-0.5 truncate">
                          {proj.framework} · {proj.stage}
                        </div>
                        <div className="text-[11px] font-mono text-[#6D717A] mt-0.5 truncate">{proj.path}</div>
                      </div>
                      <ArrowRight className="w-3.5 h-3.5 text-[#6D717A] group-hover:text-[#D4D6DC] shrink-0" />
                    </button>
                  ))
                : recentProjects.map((proj) => (
                    <button
                      key={proj.name}
                      type="button"
                      onClick={() => onQuickOpenProject(proj.template, proj.name)}
                      className="w-full px-4 py-3 text-left hover:bg-[#25272B] transition-colors flex items-center justify-between gap-3 group cursor-pointer"
                    >
                      <div className="min-w-0">
                        <div className="text-xs font-semibold text-[#E2E4E8] truncate">{proj.name}</div>
                        <div className="text-[11.5px] text-[#8F939B] mt-0.5 truncate">{proj.frameworkLabel}</div>
                        <div className="text-[11px] font-mono text-[#6D717A] mt-0.5 truncate">{proj.path}</div>
                      </div>
                      <ArrowRight className="w-3.5 h-3.5 text-[#6D717A] group-hover:text-[#D4D6DC] shrink-0" />
                    </button>
                  ))}
            </div>
          </aside>
        </main>
      )}

      {/* TAB 2: WORKLOADS & MISSING SDKS */}
      {activeTab === 'workloads' && (
        <div className="flex-1 flex flex-col min-h-0">
          <div className="flex-1 grid grid-cols-1 lg:grid-cols-12 min-h-0">
            <div className="lg:col-span-8 p-5 overflow-y-auto space-y-6 border-r border-[#2B2D30]">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h1 className="text-base font-semibold text-[#E2E4E8]">
                    Yazılım Dilleri ve Görsel Tasarım İş Yükleri
                  </h1>
                  <p className="text-xs text-[#8A8E96] mt-0.5">
                    Geliştirme yapmak istediğiniz dilleri seçin. Kurulması gereken eksik paketler sağ panelde belirtilir.
                  </p>
                </div>
                <button
                  type="button"
                  onClick={() => setActiveTab('welcome')}
                  className="text-xs text-[#88A6C7] hover:underline whitespace-nowrap shrink-0 cursor-pointer"
                >
                  Son Projelere Göz At
                </button>
              </div>

              {stages.map((st) => {
                const Icon = st.icon;
                const stageWorkloads = workloads.filter((w) => w.stage === st.key);
                return (
                  <section key={st.key} className="space-y-2.5">
                    <div className="flex items-center gap-2 text-xs font-medium text-[#B8BCC6]">
                      <Icon className="w-3.5 h-3.5 text-[#8A8E96]" />
                      <h2>{st.title}</h2>
                    </div>

                    <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5">
                      {stageWorkloads.map((wl) => {
                        const missingDeps = wl.dependencies.filter((d) => !d.installed);
                        const isFocused = focusedWorkload.id === wl.id;
                        return (
                          <div
                            key={wl.id}
                            onClick={() => setFocusedWorkloadId(wl.id)}
                            className={`rounded p-3.5 border transition-colors cursor-pointer flex flex-col justify-between gap-2.5 ${
                              wl.selected
                                ? isFocused
                                  ? 'bg-[#232830] border-[#486B94]'
                                  : 'bg-[#202226] border-[#333A44]'
                                : isFocused
                                  ? 'bg-[#1F2023] border-[#3D414A]'
                                  : 'bg-[#1C1D20] border-[#282A2E] hover:border-[#363940]'
                            }`}
                          >
                            <div className="flex items-start justify-between gap-3">
                              <div className="space-y-1 min-w-0">
                                <div className="text-xs font-semibold text-[#E2E4E8] leading-snug">{wl.title}</div>
                                <p className="text-[11.5px] text-[#8F939B] leading-relaxed">{wl.subtitle}</p>
                              </div>

                              <button
                                type="button"
                                role="checkbox"
                                aria-checked={wl.selected}
                                aria-label={`${wl.title} iş yükünü seç`}
                                onClick={(e) => {
                                  e.stopPropagation();
                                  setFocusedWorkloadId(wl.id);
                                  onToggleWorkload(wl.id);
                                }}
                                className={`w-4 h-4 rounded-sm flex items-center justify-center border shrink-0 transition-colors cursor-pointer ${
                                  wl.selected
                                    ? 'bg-[#2B5B84] border-[#3E73A3] text-white'
                                    : 'bg-[#181818] border-[#4E525A] text-transparent hover:border-[#737882]'
                                }`}
                              >
                                <Check className="w-3 h-3" />
                              </button>
                            </div>

                            <div className="pt-2 border-t border-[#282A2F] flex items-center justify-between gap-2 text-[11px]">
                              <span className="text-[#7E828C] truncate">{wl.languages.join(' · ')}</span>

                              {missingDeps.length === 0 ? (
                                <span className="inline-flex items-center gap-1 text-[#73A37E] whitespace-nowrap shrink-0">
                                  <CheckCircle2 className="w-3 h-3" />
                                  Kurulu
                                </span>
                              ) : (
                                <span className="inline-flex items-center gap-1 text-[#C4A46D] whitespace-nowrap shrink-0">
                                  <AlertTriangle className="w-3 h-3" />
                                  {missingDeps.length} paket kurulmalı
                                </span>
                              )}
                            </div>
                          </div>
                        );
                      })}
                    </div>
                  </section>
                );
              })}
            </div>

            <aside className="lg:col-span-4 bg-[#1E1F22] p-5 flex flex-col justify-between overflow-y-auto">
              <div className="space-y-4">
                <div>
                  <div className="text-[11px] text-[#858992]">Kurulum Detayları</div>
                  <h2 className="text-sm font-semibold text-[#E2E4E8] mt-0.5">{focusedWorkload.title}</h2>
                  <div className="text-[11.5px] text-[#8A8E96] mt-0.5">
                    {focusedWorkload.stageLabel} · {focusedWorkload.languages.join(' · ')}
                  </div>
                </div>

                <div className="space-y-1.5">
                  <div className="text-xs font-medium text-[#C5C8D0]">Dahil Edilen Tasarım Araçları</div>
                  <ul className="space-y-1 text-[11.5px] text-[#9498A1]">
                    {focusedWorkload.includedTools.map((tool) => (
                      <li key={tool} className="flex items-center gap-2">
                        <Check className="w-3 h-3 text-[#7A9EC2] shrink-0" />
                        <span>{tool}</span>
                      </li>
                    ))}
                  </ul>
                </div>

                <div className="space-y-2">
                  <div className="text-xs font-medium text-[#C5C8D0]">
                    Dil Derleyicileri, SDK ve LSP Gereksinimleri
                  </div>
                  <div className="space-y-1.5">
                    {focusedWorkload.dependencies.map((dep) => (
                      <div
                        key={dep.id}
                        className="p-2.5 rounded bg-[#18191B] border border-[#2A2C30] space-y-1"
                      >
                        <div className="flex items-start justify-between gap-2">
                          <label className="flex items-center gap-2 text-xs text-[#DCDFE6] cursor-pointer">
                            <input
                              type="checkbox"
                              checked={dep.installed}
                              disabled={dep.required && dep.installed}
                              onChange={() => onToggleDependency(focusedWorkload.id, dep.id)}
                              className="rounded-sm border-[#5A5D66] bg-[#232529] accent-[#2B5B84]"
                            />
                            <span className="font-mono text-[11.5px]">{dep.name}</span>
                          </label>
                          <span className="text-[11px] font-mono text-[#858992] whitespace-nowrap shrink-0">
                            {dep.sizeMb} MB
                          </span>
                        </div>
                        <p className="text-[11px] text-[#8A8E96] pl-5">{dep.description}</p>
                        <div className="pl-5 flex items-center gap-2 text-[11px]">
                          {dep.installed ? (
                            <span className="text-[#73A37E] inline-flex items-center gap-1">
                              <CheckCircle2 className="w-3 h-3" /> Sistemde kurulu (v{dep.version})
                            </span>
                          ) : (
                            <span className="text-[#C4A46D] inline-flex items-center gap-1">
                              <AlertTriangle className="w-3 h-3" />
                              {dep.required ? 'Kurulması gerekiyor' : 'İsteğe bağlı bileşen'} (v{dep.version})
                            </span>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>

                <div className="p-3 rounded bg-[#222428] border border-[#2E3138] space-y-1.5">
                  <div className="flex items-center justify-between text-xs">
                    <span className="text-[#C5C8D0] font-medium">Seçili İş Yükleri</span>
                    <span className="font-mono text-[#D4D6DC]">
                      {workloads.filter((w) => w.selected).length} aktif
                    </span>
                  </div>
                  {missingSummary.missingCount > 0 ? (
                    <p className="text-[11.5px] text-[#C4A46D] leading-relaxed">
                      Tam görsel tasarım ve LSP desteği için{' '}
                      <strong className="font-semibold text-[#DCDFE6]">{missingSummary.missingCount} eksik paket</strong>{' '}
                      ({missingSummary.totalGb} GB) kurulmalıdır.
                    </p>
                  ) : (
                    <p className="text-[11.5px] text-[#73A37E]">
                      Seçili tüm yazılım dilleri, LSP sunucuları ve görsel tasarımcılar kullanıma hazır.
                    </p>
                  )}
                </div>
              </div>

              {(isInstalling || Boolean(installStatusText)) && (
                <div className="mt-4 p-3 rounded bg-[#18191B] border border-[#3B5B82] space-y-1.5">
                  <div className="flex items-center justify-between text-xs">
                    <span className="text-[#DCDFE6] truncate">{installStatusText}</span>
                    <span className="font-mono text-[#88A6C7]">{installProgress}%</span>
                  </div>
                  <div className="w-full h-1 bg-[#2B2D30] rounded-full overflow-hidden">
                    <div
                      className="h-full bg-[#3B6EA5] transition-transform duration-150 origin-left"
                      style={{ transform: `scaleX(${installProgress / 100})` }}
                    />
                  </div>
                </div>
              )}
            </aside>
          </div>

          <footer className="px-6 py-3 bg-[#1E1F22] border-t border-[#2B2D30] flex flex-wrap items-center justify-between gap-4 shrink-0">
            <div className="flex items-center gap-2.5 text-xs text-[#8A8E96]">
              <HardDrive className="w-3.5 h-3.5 text-[#777B84] shrink-0" />
              <span>Sistem Tarama:</span>
              <code className="font-mono text-[#CCCCCC]">PATH / Fedora &amp; BlazeOS yerel araç zinciri</code>
            </div>

            <div className="flex items-center gap-3">
              <div className="text-xs text-[#8A8E96] font-mono">
                Eksik Araç: <strong className="text-[#DCDFE6]">{missingSummary.missingCount}</strong>
              </div>

              <button
                type="button"
                data-testid="rescan-sdk-btn"
                disabled={isInstalling}
                onClick={() => onInstallMissing()}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 text-xs font-medium text-[#E2E4E8] bg-[#2D3139] hover:bg-[#373C46] border border-[#414752] disabled:opacity-50 rounded transition-colors whitespace-nowrap shrink-0 cursor-pointer"
              >
                <Download className="w-3.5 h-3.5" />
                {isInstalling ? 'Sistem Taranıyor...' : 'Sistemi Yeniden Tara (SDK & LSP Doğrula)'}
              </button>

              <button
                type="button"
                onClick={() => onOpenWizard()}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 text-xs font-medium text-[#E8ECEF] bg-[#2B5B84] hover:bg-[#336996] rounded transition-colors whitespace-nowrap shrink-0 cursor-pointer"
              >
                Proje Oluşturma Adımına Geç
                <ArrowRight className="w-3.5 h-3.5" />
              </button>
            </div>
          </footer>
        </div>
      )}

      {/* TAB 3: INDIVIDUAL SDK & LSP PACKAGES */}
      {activeTab === 'components' && (
        <main className="flex-1 min-h-0 overflow-y-auto max-w-6xl w-full mx-auto px-6 py-6 flex flex-col gap-4">
          <div className="flex flex-wrap items-center justify-between gap-4">
            <div>
              <h1 className="text-base font-semibold text-[#E2E4E8]">Bireysel Derleyici, SDK ve LSP Bileşenleri</h1>
              <p className="text-xs text-[#8A8E96]">
                rust-analyzer, libgtk-4-dev, qt6-declarative, slint-lsp ve Android SDK bileşenlerinin durumu
              </p>
            </div>
            <div className="relative w-72">
              <Search className="w-3.5 h-3.5 text-[#777B84] absolute left-3 top-1/2 -translate-y-1/2" />
              <input
                type="search"
                value={componentQuery}
                onChange={(e) => setComponentQuery(e.target.value)}
                placeholder="SDK veya LSP paketi ara..."
                aria-label="SDK veya LSP paketi ara"
                className="w-full pl-8 pr-3 py-1.5 text-xs bg-[#202124] border border-[#32353B] rounded text-[#E2E4E8] placeholder-[#777B84] focus:outline-none focus:border-[#3B6EA5]"
              />
            </div>
          </div>

          <div className="border border-[#2B2D30] rounded bg-[#1E1F22] overflow-hidden">
            <table className="w-full text-left border-collapse text-xs">
              <thead>
                <tr className="border-b border-[#2B2D30] text-[#8F939B] bg-[#222327]">
                  <th className="py-2 px-4 font-medium">Paket / Dil Sunucusu</th>
                  <th className="py-2 px-4 font-medium">Bağlı İş Yükü</th>
                  <th className="py-2 px-4 font-medium text-right">Sürüm</th>
                  <th className="py-2 px-4 font-medium text-right">Boyut</th>
                  <th className="py-2 px-4 font-medium text-right">Durum</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[#282A2E]">
                {allDependencies.map(({ workload, dep }) => (
                  <tr key={`${workload.id}-${dep.id}`} className="hover:bg-[#24262A] transition-colors">
                    <td className="py-2.5 px-4">
                      <div className="font-mono font-medium text-[#DCDFE6]">{dep.name}</div>
                      <div className="text-[#858992] mt-0.5">{dep.description}</div>
                    </td>
                    <td className="py-2.5 px-4 text-[#9DA1AA]">{workload.title}</td>
                    <td className="py-2.5 px-4 text-right font-mono text-[#8F939B] whitespace-nowrap">
                      {dep.version}
                    </td>
                    <td className="py-2.5 px-4 text-right font-mono text-[#8F939B] whitespace-nowrap">
                      {dep.sizeMb} MB
                    </td>
                    <td className="py-2.5 px-4 text-right whitespace-nowrap">
                      {dep.installed ? (
                        <span className="inline-flex items-center gap-1 text-[#73A37E]">
                          <CheckCircle2 className="w-3 h-3" /> Sistemde Kurulu
                        </span>
                      ) : (
                        <button
                          type="button"
                          disabled={isInstalling}
                          onClick={() => onInstallMissing([workload.id])}
                          className="inline-flex items-center gap-1 px-2.5 py-1 rounded bg-[#2D3139] hover:bg-[#373C46] border border-[#414752] text-[#E2E4E8] text-[11px] font-medium cursor-pointer"
                        >
                          <Download className="w-3 h-3" /> Yeniden Tara
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </main>
      )}
    </div>
  );
};
