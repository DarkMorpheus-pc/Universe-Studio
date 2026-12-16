import React, { useEffect, useMemo, useState } from 'react';
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  CheckCircle2,
  Download,
  FolderPlus,
  Search,
  Shield,
  X,
} from 'lucide-react';
import { AiPermissionLevel, ProjectTemplate, WorkloadItem } from '../types/ide';
import { PROJECT_TEMPLATES } from '../engine/ideData';

interface ProjectWizardModalProps {
  isOpen: boolean;
  onClose: () => void;
  workloads: WorkloadItem[];
  onInstallWorkloadSdk: (workloadId: string) => void;
  isInstalling: boolean;
  initialTemplate?: ProjectTemplate;
  defaultLocationDir?: string;
  onPickFolder?: () => Promise<string | null>;
  onCreateProject: (params: {
    template: ProjectTemplate;
    projectName: string;
    location: string;
    packageId: string;
    initialPermissionLevel: AiPermissionLevel;
  }) => Promise<string | null> | string | null | void;
}

export const ProjectWizardModal: React.FC<ProjectWizardModalProps> = ({
  isOpen,
  onClose,
  workloads,
  onInstallWorkloadSdk,
  isInstalling,
  initialTemplate,
  defaultLocationDir,
  onPickFolder,
  onCreateProject,
}) => {
  const [step, setStep] = useState<1 | 2>(1);
  const [searchQuery, setSearchQuery] = useState('');
  const [languageFilter, setLanguageFilter] = useState('all');
  const [platformFilter, setPlatformFilter] = useState('all');
  const [stageFilter, setStageFilter] = useState('all');
  const [selectedTemplate, setSelectedTemplate] = useState<ProjectTemplate>(
    initialTemplate || PROJECT_TEMPLATES[0]
  );

  const [projectName, setProjectName] = useState('BlazeMotionApp');
  const [locationDir, setLocationDir] = useState(defaultLocationDir || '~/Projects');
  const [packageId, setPackageId] = useState('com.blaze.motionapp');
  const [permissionLevel, setPermissionLevel] = useState<AiPermissionLevel>(2);
  const [validationError, setValidationError] = useState('');
  const [submitting, setSubmitting] = useState(false);

  useEffect(() => {
    if (isOpen) {
      setStep(1);
      setValidationError('');
      if (defaultLocationDir) {
        setLocationDir(defaultLocationDir);
      }
      if (initialTemplate) {
        setSelectedTemplate(initialTemplate);
        setPackageId(initialTemplate.defaultPackageId);
      }
    }
  }, [isOpen, initialTemplate, defaultLocationDir]);

  const languages = useMemo(
    () => Array.from(new Set(PROJECT_TEMPLATES.map((t) => t.language))),
    []
  );
  const platforms = useMemo(
    () => Array.from(new Set(PROJECT_TEMPLATES.map((t) => t.platform))),
    []
  );

  const filteredTemplates = useMemo(() => {
    return PROJECT_TEMPLATES.filter((tpl) => {
      if (languageFilter !== 'all' && tpl.language !== languageFilter) return false;
      if (platformFilter !== 'all' && tpl.platform !== platformFilter) return false;
      if (stageFilter !== 'all' && tpl.stage !== stageFilter) return false;
      const q = searchQuery.trim().toLowerCase();
      if (!q) return true;
      return (
        tpl.name.toLowerCase().includes(q) ||
        tpl.description.toLowerCase().includes(q) ||
        tpl.tags.some((tag) => tag.toLowerCase().includes(q))
      );
    });
  }, [searchQuery, languageFilter, platformFilter, stageFilter]);

  if (!isOpen) return null;

  const selectedWorkload = workloads.find((w) => w.id === selectedTemplate.workloadId);
  const missingDeps = selectedWorkload
    ? selectedWorkload.dependencies.filter((d) => d.required && !d.installed)
    : [];

  const handleSelectTemplate = (tpl: ProjectTemplate) => {
    setSelectedTemplate(tpl);
    setPackageId(tpl.defaultPackageId);
  };

  const handleFinishCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (submitting) return;
    const trimmedName = projectName.trim();
    const trimmedLoc = locationDir.trim();
    const trimmedPkg = packageId.trim();
    if (!trimmedName) {
      setValidationError('Lütfen geçerli bir proje adı girin.');
      return;
    }
    if (!trimmedLoc) {
      setValidationError('Lütfen proje kayıt dizinini belirtin.');
      return;
    }
    if (!trimmedPkg) {
      setValidationError('Lütfen paket / uygulama kimliğini girin.');
      return;
    }
    setValidationError('');
    setSubmitting(true);
    try {
      const errMsg = await onCreateProject({
        template: selectedTemplate,
        projectName: trimmedName,
        location: `${trimmedLoc.replace(/\/$/, '')}/${trimmedName}`,
        packageId: trimmedPkg,
        initialPermissionLevel: permissionLevel,
      });
      if (typeof errMsg === 'string' && errMsg.trim().length > 0) {
        setValidationError(errMsg);
      }
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="wizard-dialog-title"
      className="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4"
    >
      <div className="w-full max-w-5xl bg-[#1E1F22] border border-[#31343A] rounded-md shadow-2xl flex flex-col max-h-[88vh] overflow-hidden text-[#CCCCCC]">
        <div className="px-5 py-3.5 bg-[#252526] border-b border-[#2F3136] flex items-center justify-between">
          <div>
            <h2 id="wizard-dialog-title" className="text-sm font-semibold text-[#E2E4E8]">
              {step === 1 ? 'Yeni Proje Oluştur — Şablon Seçimi' : 'Yeni Projenizi Yapılandırın'}
            </h2>
            <p className="text-[11.5px] text-[#8A8E96] mt-0.5">
              {step === 1
                ? 'Adım 1 / 2 · Dil, platform ve görsel tasarımcı şablonları'
                : `Adım 2 / 2 · Seçilen Şablon: ${selectedTemplate.name}`}
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Proje oluşturma penceresini kapat"
            className="p-1 rounded text-[#8A8E96] hover:text-[#E2E4E8] hover:bg-[#313338] transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        {step === 1 && (
          <div className="flex-1 grid grid-cols-1 md:grid-cols-12 min-h-0 overflow-hidden">
            <aside className="md:col-span-4 border-r border-[#2B2D30] p-3.5 overflow-y-auto space-y-2 bg-[#1A1B1D]">
              <div className="text-xs font-medium text-[#B8BCC6] px-1">Son Kullanılan Şablonlar</div>
              <div className="space-y-0.5">
                {PROJECT_TEMPLATES.slice(0, 6).map((tpl) => (
                  <button
                    key={tpl.id}
                    type="button"
                    onClick={() => handleSelectTemplate(tpl)}
                    className={`w-full px-2.5 py-2 rounded text-left text-xs flex items-center justify-between gap-2 transition-colors cursor-pointer ${
                      selectedTemplate.id === tpl.id
                        ? 'bg-[#263547] text-[#E8ECEF] font-medium border border-[#3E6288]'
                        : 'text-[#9DA1AA] hover:bg-[#232528] border border-transparent'
                    }`}
                  >
                    <span className="truncate">{tpl.name}</span>
                    <span className="text-[11px] text-[#7D818A] shrink-0">{tpl.language}</span>
                  </button>
                ))}
              </div>
            </aside>

            <div className="md:col-span-8 p-4 flex flex-col gap-3.5 min-h-0 overflow-hidden">
              <div className="space-y-2.5 shrink-0">
                <div className="flex items-center gap-2">
                  <div className="relative flex-1">
                    <Search className="w-3.5 h-3.5 text-[#777B84] absolute left-3 top-1/2 -translate-y-1/2" />
                    <input
                      type="search"
                      value={searchQuery}
                      onChange={(e) => setSearchQuery(e.target.value)}
                      placeholder="Şablon ara (örn: React, GTK4, Slint, WinForms, Compose)..."
                      aria-label="Proje şablonu ara"
                      className="w-full pl-8 pr-3 py-1.5 text-xs bg-[#181818] border border-[#32353C] rounded text-[#E2E4E8] placeholder-[#777B84] focus:outline-none focus:border-[#3B6EA5]"
                    />
                  </div>
                  {(searchQuery || languageFilter !== 'all' || platformFilter !== 'all' || stageFilter !== 'all') && (
                    <button
                      type="button"
                      onClick={() => {
                        setSearchQuery('');
                        setLanguageFilter('all');
                        setPlatformFilter('all');
                        setStageFilter('all');
                      }}
                      className="px-2 py-1.5 text-xs text-[#88A6C7] hover:underline whitespace-nowrap shrink-0 cursor-pointer"
                    >
                      Temizle
                    </button>
                  )}
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-3 gap-2">
                  <select
                    aria-label="Dile göre filtrele"
                    value={languageFilter}
                    onChange={(e) => setLanguageFilter(e.target.value)}
                    className="px-2.5 py-1.5 text-xs bg-[#222428] border border-[#33363E] rounded text-[#DCDFE6] focus:outline-none focus:border-[#3B6EA5]"
                  >
                    <option value="all">Tüm Diller</option>
                    {languages.map((lang) => (
                      <option key={lang} value={lang}>
                        {lang}
                      </option>
                    ))}
                  </select>

                  <select
                    aria-label="Platforma göre filtrele"
                    value={platformFilter}
                    onChange={(e) => setPlatformFilter(e.target.value)}
                    className="px-2.5 py-1.5 text-xs bg-[#222428] border border-[#33363E] rounded text-[#DCDFE6] focus:outline-none focus:border-[#3B6EA5]"
                  >
                    <option value="all">Tüm Platformlar</option>
                    {platforms.map((plat) => (
                      <option key={plat} value={plat}>
                        {plat}
                      </option>
                    ))}
                  </select>

                  <select
                    aria-label="Tasarım aşamasına göre filtrele"
                    value={stageFilter}
                    onChange={(e) => setStageFilter(e.target.value)}
                    className="px-2.5 py-1.5 text-xs bg-[#222428] border border-[#33363E] rounded text-[#DCDFE6] focus:outline-none focus:border-[#3B6EA5]"
                  >
                    <option value="all">Tüm Tasarım Modları</option>
                    <option value="stage1-web">1. Aşama · Web Designer</option>
                    <option value="stage2-desktop">2. Aşama · Desktop Designer</option>
                    <option value="stage3-mobile">3. Aşama · Mobile Designer</option>
                  </select>
                </div>
              </div>

              <div className="flex-1 overflow-y-auto space-y-2 pr-1">
                {filteredTemplates.length === 0 ? (
                  <div className="p-8 text-center border border-dashed border-[#32353C] rounded text-xs text-[#8A8E96]">
                    Arama kriterlerinize uygun proje şablonu bulunamadı.
                  </div>
                ) : (
                  filteredTemplates.map((tpl) => {
                    const isSelected = selectedTemplate.id === tpl.id;
                    const wl = workloads.find((w) => w.id === tpl.workloadId);
                    const tplMissing = wl ? wl.dependencies.filter((d) => d.required && !d.installed) : [];
                    return (
                      <div
                        key={tpl.id}
                        onClick={() => handleSelectTemplate(tpl)}
                        onDoubleClick={() => {
                          handleSelectTemplate(tpl);
                          setStep(2);
                        }}
                        className={`p-3 rounded border transition-colors cursor-pointer ${
                          isSelected
                            ? 'bg-[#232D3B] border-[#486B94]'
                            : 'bg-[#191A1D] border-[#2A2C32] hover:border-[#3A3E46]'
                        }`}
                      >
                        <div className="flex items-start justify-between gap-3">
                          <div className="text-xs font-semibold text-[#E2E4E8]">{tpl.name}</div>
                          {tplMissing.length === 0 ? (
                            <span className="inline-flex items-center gap-1 text-[11px] text-[#73A37E] whitespace-nowrap shrink-0">
                              <CheckCircle2 className="w-3 h-3" /> SDK Hazır
                            </span>
                          ) : (
                            <span className="inline-flex items-center gap-1 text-[11px] text-[#C4A46D] whitespace-nowrap shrink-0">
                              <AlertTriangle className="w-3 h-3" /> {tplMissing[0].name} gerekli
                            </span>
                          )}
                        </div>
                        <p className="text-[11.5px] text-[#9498A1] mt-1 leading-relaxed">{tpl.description}</p>
                        <div className="mt-2 text-[11px] text-[#7A7E87]">
                          {tpl.language} · {tpl.platform} · {tpl.stageBadge}
                        </div>
                      </div>
                    );
                  })
                )}
              </div>

              {missingDeps.length > 0 && selectedWorkload && (
                <div className="p-2.5 rounded bg-[#26231C] border border-[#4D422C] flex flex-wrap items-center justify-between gap-3 shrink-0">
                  <div className="text-xs text-[#D4BE94]">
                    <strong className="font-semibold">Kurulması Gereken Paket:</strong>{' '}
                    {missingDeps.map((d) => d.name).join(', ')} henüz kurulu değil.
                  </div>
                  <button
                    type="button"
                    disabled={isInstalling}
                    onClick={() => onInstallWorkloadSdk(selectedWorkload.id)}
                    className="inline-flex items-center gap-1.5 px-3 py-1 rounded bg-[#3A3324] hover:bg-[#4A412E] border border-[#61543B] text-[#E6D5B3] text-xs font-medium cursor-pointer whitespace-nowrap shrink-0"
                  >
                    <Download className="w-3 h-3" />
                    {isInstalling ? 'Taranıyor...' : 'Sistemi Yeniden Tara (SDK Doğrula)'}
                  </button>
                </div>
              )}
            </div>
          </div>
        )}

        {step === 2 && (
          <form id="create-project-form" onSubmit={handleFinishCreate} className="p-5 space-y-4 overflow-y-auto">
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-1">
                <label htmlFor="proj-name-input" className="block text-xs font-medium text-[#C5C8D0]">
                  Proje Adı
                </label>
                <input
                  id="proj-name-input"
                  type="text"
                  value={projectName}
                  onChange={(e) => setProjectName(e.target.value)}
                  placeholder="Örn: BlazeDesktopApp"
                  className="w-full px-3 py-1.5 text-xs bg-[#181818] border border-[#33363C] rounded text-[#E2E4E8] focus:outline-none focus:border-[#3B6EA5]"
                />
              </div>

              <div className="space-y-1">
                <label htmlFor="proj-pkg-input" className="block text-xs font-medium text-[#C5C8D0]">
                  Paket / Uygulama Kimliği (Namespace / App ID)
                </label>
                <input
                  id="proj-pkg-input"
                  type="text"
                  value={packageId}
                  onChange={(e) => setPackageId(e.target.value)}
                  className="w-full px-3 py-1.5 text-xs font-mono bg-[#181818] border border-[#33363C] rounded text-[#E2E4E8] focus:outline-none focus:border-[#3B6EA5]"
                />
              </div>

              <div className="space-y-1 md:col-span-2">
                <label htmlFor="proj-loc-input" className="block text-xs font-medium text-[#C5C8D0]">
                  Proje Konumu
                </label>
                <div className="flex items-center gap-2">
                  <input
                    id="proj-loc-input"
                    type="text"
                    value={locationDir}
                    onChange={(e) => setLocationDir(e.target.value)}
                    className="flex-1 px-3 py-1.5 text-xs font-mono bg-[#181818] border border-[#33363C] rounded text-[#E2E4E8] focus:outline-none focus:border-[#3B6EA5]"
                  />
                  {onPickFolder && (
                    <button
                      type="button"
                      onClick={async () => {
                        const chosen = await onPickFolder();
                        if (chosen) setLocationDir(chosen);
                      }}
                      className="px-3 py-1.5 text-xs bg-[#26282D] hover:bg-[#31343B] border border-[#3A3E46] rounded text-[#DCDFE6] cursor-pointer shrink-0"
                    >
                      Gözat...
                    </button>
                  )}
                </div>
                <p className="text-[11px] text-[#858992] font-mono">
                  Tam Dizin: {locationDir.replace(/\/$/, '')}/{projectName.trim() || 'Proje'}
                </p>
              </div>
            </div>

            <div className="p-3.5 rounded bg-[#18191B] border border-[#2B2D33] space-y-2.5">
              <div className="flex items-center gap-2 text-xs font-medium text-[#D4D6DC]">
                <Shield className="w-3.5 h-3.5 text-[#88A6C7]" />
                <span>BlazeAI Yerel Model Başlangıç İzin Seviyesi</span>
              </div>
              <div className="grid grid-cols-1 sm:grid-cols-5 gap-2">
                {(
                  [
                    { lvl: 0 as const, title: 'Seviye 0', desc: 'Yalnızca yanıtlar' },
                    { lvl: 1 as const, title: 'Seviye 1', desc: 'Kod önerir' },
                    { lvl: 2 as const, title: 'Seviye 2 (Önerilen)', desc: 'Diff sunar & onay bekler' },
                    { lvl: 3 as const, title: 'Seviye 3', desc: 'İzinli dosya düzenler' },
                    { lvl: 4 as const, title: 'Seviye 4', desc: 'Test & otomatik düzeltme' },
                  ] as const
                ).map((item) => (
                  <button
                    key={item.lvl}
                    type="button"
                    onClick={() => setPermissionLevel(item.lvl)}
                    className={`p-2 rounded border text-left transition-colors cursor-pointer ${
                      permissionLevel === item.lvl
                        ? 'bg-[#232D3B] border-[#486B94] text-[#E8ECEF]'
                        : 'bg-[#1D1E21] border-[#2C2E34] text-[#8F939B] hover:border-[#3E424A]'
                    }`}
                  >
                    <div className="text-xs font-semibold">{item.title}</div>
                    <div className="text-[11px] opacity-80 mt-0.5">{item.desc}</div>
                  </button>
                ))}
              </div>
            </div>

            {validationError && (
              <div role="alert" className="p-2.5 rounded bg-[#302022] border border-[#5C3539] text-xs text-[#E0A8AC]">
                {validationError}
              </div>
            )}
          </form>
        )}

        <div className="px-5 py-3 bg-[#252526] border-t border-[#2F3136] flex items-center justify-between">
          <div className="text-xs text-[#8A8E96]">
            {selectedTemplate.stageBadge} · {selectedTemplate.language}
          </div>
          <div className="flex items-center gap-2">
            {step === 2 ? (
              <button
                type="button"
                onClick={() => setStep(1)}
                className="inline-flex items-center gap-1.5 px-3.5 py-1.5 text-xs font-medium text-[#CCCCCC] bg-[#2D2F34] hover:bg-[#363940] rounded transition-colors cursor-pointer"
              >
                <ArrowLeft className="w-3.5 h-3.5" />
                Geri
              </button>
            ) : (
              <button
                type="button"
                onClick={onClose}
                className="px-3.5 py-1.5 text-xs font-medium text-[#CCCCCC] bg-[#2D2F34] hover:bg-[#363940] rounded transition-colors cursor-pointer"
              >
                İptal
              </button>
            )}

            {step === 1 ? (
              <button
                key="wizard-next-btn"
                type="button"
                onClick={(e) => {
                  e.preventDefault();
                  setStep(2);
                }}
                className="inline-flex items-center gap-1.5 px-4 py-1.5 text-xs font-medium text-white bg-[#2B5B84] hover:bg-[#336996] rounded transition-colors cursor-pointer"
              >
                İleri
                <ArrowRight className="w-3.5 h-3.5" />
              </button>
            ) : (
              <button
                key="wizard-submit-btn"
                type="submit"
                form="create-project-form"
                className="inline-flex items-center gap-1.5 px-4 py-1.5 text-xs font-medium text-white bg-[#2B5B84] hover:bg-[#336996] rounded transition-colors cursor-pointer"
              >
                <FolderPlus className="w-3.5 h-3.5" />
                Projeyi Oluştur
              </button>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
