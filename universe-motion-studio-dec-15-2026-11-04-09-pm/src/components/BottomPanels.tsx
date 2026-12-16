import React, { useRef, useState } from 'react';
import {
  Check,
  CheckCircle2,
  Cpu,
  Eye,
  Send,
  ShieldCheck,
  Square,
  Terminal as TerminalIcon,
  Trash2,
  X,
} from 'lucide-react';
import {
  ActiveProject,
  AiPermissionLevel,
  OutputLogEntry,
  PendingAiPatch,
} from '../types/ide';
import { BlazeMotionCapabilities, LlmRuntimeStatus } from '../engine/tauriBridge';
import { Stage7ToolsPanel } from './Stage7ToolsPanel';
import { TerminalPanel } from './TerminalPanel';

interface BottomPanelsProps {
  project: ActiveProject;
  logs: OutputLogEntry[];
  onClearLogs: () => void;
  aiModel: string;
  onChangeAiModel: (model: string) => void;
  aiPersonaId: string;
  onChangeAiPersonaId: (personaId: string) => void;
  llmRuntimeStatus?: LlmRuntimeStatus | null;
  isAiStreaming?: boolean;
  onCancelAiStream?: () => void;
  blazeCapabilities?: BlazeMotionCapabilities | null;
  permissionLevel: AiPermissionLevel;
  onChangePermissionLevel: (lvl: AiPermissionLevel) => void;
  aiMessages: Array<{ id: string; role: 'user' | 'assistant'; text: string; personaName?: string }>;
  pendingPatch: PendingAiPatch | null;
  onSendAiPrompt: (prompt: string) => void;
  onApprovePatch: () => void;
  onRejectPatch: () => void;
  height: number;
  leftPercent: number;
  onResizeLeftPercent: (nextPercent: number) => void;
  requestedLeftTab?: { tab: 'output' | 'terminal' | 'lsp' | 'tools'; seq: number } | null;
}

const PERMISSION_LABELS: Record<AiPermissionLevel, string> = {
  0: 'Seviye 0 · Salt Yanıt',
  1: 'Seviye 1 · Kod Önerisi',
  2: 'Seviye 2 · Diff & Onay',
  3: 'Seviye 3 · İzinli Düzenleme',
  4: 'Seviye 4 · Test & Oto-Düzelt',
};

export const BottomPanels: React.FC<BottomPanelsProps> = ({
  project,
  logs,
  onClearLogs,
  aiModel,
  onChangeAiModel,
  aiPersonaId,
  onChangeAiPersonaId,
  llmRuntimeStatus,
  isAiStreaming = false,
  onCancelAiStream,
  blazeCapabilities,
  permissionLevel,
  onChangePermissionLevel,
  aiMessages,
  pendingPatch,
  onSendAiPrompt,
  onApprovePatch,
  onRejectPatch,
  height,
  leftPercent,
  onResizeLeftPercent,
  requestedLeftTab,
}) => {
  const [leftTab, setLeftTab] = useState<'output' | 'terminal' | 'lsp' | 'tools'>('output');

  React.useEffect(() => {
    if (requestedLeftTab) {
      setLeftTab(requestedLeftTab.tab);
    }
  }, [requestedLeftTab]);
  const [promptInput, setPromptInput] = useState('');
  const [showDiffModal, setShowDiffModal] = useState(false);
  const [resizingSplit, setResizingSplit] = useState(false);

  const containerRef = useRef<HTMLElement>(null);

  const handlePromptSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = promptInput.trim();
    if (!trimmed) return;
    onSendAiPrompt(trimmed);
    setPromptInput('');
  };

  return (
    <section
      ref={containerRef}
      style={{ height }}
      aria-label="Alt çıktı ve yerel yapay zeka panelleri"
      className="bg-[#181818] border-t border-[#2B2D30] flex shrink-0 overflow-hidden"
    >
      {/* BOTTOM-LEFT: OUTPUT, TERMINAL & LSP DIAGNOSTICS */}
      <div
        style={{ width: `${leftPercent}%` }}
        className="border-r border-[#2B2D30] flex flex-col min-h-0 min-w-0 shrink-0"
      >
        <div className="h-7 px-3 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between gap-2 shrink-0">
          <div className="flex items-center gap-4 text-[11.5px]">
            <button
              type="button"
              onClick={() => setLeftTab('output')}
              className={`py-1 border-b-2 transition-colors cursor-pointer whitespace-nowrap ${
                leftTab === 'output'
                  ? 'border-[#4D78A8] text-[#E2E4E8] font-medium'
                  : 'border-transparent text-[#8A8E96] hover:text-[#D4D6DC]'
              }`}
            >
              Çıktı ({logs.length})
            </button>
            <button
              type="button"
              onClick={() => setLeftTab('terminal')}
              className={`inline-flex items-center gap-1 py-1 border-b-2 transition-colors cursor-pointer whitespace-nowrap ${
                leftTab === 'terminal'
                  ? 'border-[#4D78A8] text-[#E2E4E8] font-medium'
                  : 'border-transparent text-[#8A8E96] hover:text-[#D4D6DC]'
              }`}
            >
              <TerminalIcon className="w-3 h-3" />
              Terminal
            </button>
            <button
              type="button"
              data-testid="bottom-tab-tools"
              onClick={() => setLeftTab('tools')}
              className={`py-1 border-b-2 transition-colors cursor-pointer whitespace-nowrap ${
                leftTab === 'tools'
                  ? 'border-[#4D78A8] text-[#E2E4E8] font-medium'
                  : 'border-transparent text-[#8A8E96] hover:text-[#D4D6DC]'
              }`}
            >
              Araçlar &amp; Debug
            </button>
            <button
              type="button"
              onClick={() => setLeftTab('lsp')}
              className={`py-1 border-b-2 transition-colors cursor-pointer whitespace-nowrap ${
                leftTab === 'lsp'
                  ? 'border-[#4D78A8] text-[#E2E4E8] font-medium'
                  : 'border-transparent text-[#8A8E96] hover:text-[#D4D6DC]'
              }`}
            >
              LSP &amp; AST Analizi (0 Hata)
            </button>
          </div>

          {leftTab === 'output' && (
            <button
              type="button"
              onClick={onClearLogs}
              aria-label="Çıktı kayıtlarını temizle"
              className="p-1 text-[#8A8E96] hover:text-[#E2E4E8] transition-colors cursor-pointer"
            >
              <Trash2 className="w-3.5 h-3.5" />
            </button>
          )}
        </div>

        {/* Output Log Entries */}
        {leftTab === 'output' && (
          <div className="flex-1 overflow-y-auto p-2 space-y-1 font-mono text-[11px]">
            {logs.length === 0 ? (
              <div className="text-[#6E727A] px-1">Çıktı günlüğü temiz.</div>
            ) : (
              logs.map((entry) => (
                <div key={entry.id} className="flex items-start gap-2 leading-relaxed">
                  <span className="text-[#5C6068] shrink-0">[{entry.timestamp}]</span>
                  <span className="text-[#8A99AD] shrink-0">[{entry.source}]</span>
                  <span
                    className={
                      entry.level === 'success'
                        ? 'text-[#73A37E]'
                        : entry.level === 'warn'
                          ? 'text-[#C4A46D]'
                          : entry.level === 'error'
                            ? 'text-[#C77272]'
                            : 'text-[#CCCCCC]'
                    }
                  >
                    {entry.message}
                  </span>
                </div>
              ))
            )}
          </div>
        )}

        {/* Real PTY terminal (kept mounted so sessions + scrollback survive tab switches) */}
        <TerminalPanel visible={leftTab === 'terminal'} projectKey={project.diskRootPath || project.name} />

        {/* LSP & Source Map Table */}
        {leftTab === 'lsp' && (
          <div className="flex-1 overflow-y-auto p-2.5 text-xs space-y-1.5">
            <div className="flex items-center gap-2 text-[#73A37E] font-medium">
              <CheckCircle2 className="w-3.5 h-3.5" />
              <span>
                {project.template.language} LSP &amp; Tree-sitter AST aktif — Görsel şema ile kaynak kodu
                senkronize.
              </span>
            </div>
            <div className="text-[11px] text-[#8F939B]">
              Elle yazılan özel kod blokları (<code className="font-mono text-[#D4D6DC]">@blaze-user-code</code>)
              koruma altında. Çevrimdışı modda çalışmaya hazır.
            </div>
          </div>
        )}

        {leftTab === 'tools' && (
          <div className="flex-1 min-h-0 overflow-hidden">
            <Stage7ToolsPanel project={project} />
          </div>
        )}
      </div>

      {/* Vertical Resize Sash between Output/Terminal and BlazeAI */}
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Çıktı ve BlazeAI panel genişliğini boyutlandır"
        data-active={resizingSplit}
        onPointerDown={(e) => {
          e.preventDefault();
          e.currentTarget.setPointerCapture(e.pointerId);
          setResizingSplit(true);
        }}
        onPointerMove={(e) => {
          if (!resizingSplit || !containerRef.current) return;
          const rect = containerRef.current.getBoundingClientRect();
          if (rect.width <= 0) return;
          const pct = ((e.clientX - rect.left) / rect.width) * 100;
          onResizeLeftPercent(pct);
        }}
        onPointerUp={(e) => {
          if (!resizingSplit) return;
          e.currentTarget.releasePointerCapture(e.pointerId);
          setResizingSplit(false);
        }}
        className="ide-sash-v -ml-[2px] -mr-[2px]"
      />

      {/* BOTTOM-RIGHT: BLAZEAI LOCAL ASSISTANT (Restrained VS Code Chat Aesthetic) */}
      <div className="flex-1 bg-[#1B1C1E] flex flex-col min-h-0 min-w-0">
        {/* BlazeAI Header */}
        <div className="h-7 px-2.5 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center justify-between gap-2 shrink-0 min-w-0">
          <div className="flex items-center gap-1.5 shrink-0">
            <Cpu className="w-3.5 h-3.5 text-[#8F939B] shrink-0" />
            <span className="text-[11.5px] font-medium text-[#E2E4E8] whitespace-nowrap">BlazeAI Motion</span>
            <span
              data-testid="blazeai-runtime-badge"
              title="Blaze AI Motion yerel hafıza ve LLM servis durumu"
              className={`hidden xl:inline text-[10px] font-mono whitespace-nowrap ${
                llmRuntimeStatus?.ollamaOnline || llmRuntimeStatus?.llamacppOnline
                  ? 'text-[#73A37E]'
                  : 'text-[#8F939B]'
              }`}
            >
              {llmRuntimeStatus?.ollamaOnline
                ? '· Ollama Aktif'
                : llmRuntimeStatus?.llamacppOnline
                  ? '· llama.cpp Aktif'
                  : '· Hafıza Aktif'}
            </span>
          </div>

          <div className="flex items-center gap-1 min-w-0">
            <select
              data-testid="blazeai-persona-select"
              aria-label="BlazeAI Karakteri seçin"
              value={aiPersonaId}
              onChange={(e) => onChangeAiPersonaId(e.target.value)}
              className="max-w-[106px] px-1.5 py-0.5 text-[10.5px] bg-[#181818] border border-[#303338] rounded-sm text-[#D6B4FC] truncate focus:outline-none focus:border-[#3B6EA5]"
            >
              {blazeCapabilities?.personas && blazeCapabilities.personas.length > 0 ? (
                blazeCapabilities.personas.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name}
                  </option>
                ))
              ) : (
                <>
                  <option value="persephone">Persephone</option>
                  <option value="stolas">Stolas</option>
                  <option value="koz">Köz</option>
                </>
              )}
            </select>

            <select
              aria-label="BlazeAI Motion modeli seçin"
              value={aiModel}
              onChange={(e) => onChangeAiModel(e.target.value)}
              className="max-w-[148px] px-1.5 py-0.5 text-[10.5px] bg-[#181818] border border-[#303338] rounded-sm text-[#CCCCCC] truncate focus:outline-none focus:border-[#3B6EA5]"
            >
              <optgroup label="Blaze AI Motion · Yerel Modeller">
                {blazeCapabilities && blazeCapabilities.localModels.length > 0 ? (
                  blazeCapabilities.localModels.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.id} (Yerel)
                    </option>
                  ))
                ) : (
                  <>
                    <option value="qwen3.5:9b">qwen3.5:9b (Yerel)</option>
                    <option value="qwen3.5:4b">qwen3.5:4b (Yerel)</option>
                    <option value="deepseek-coder:6.7b">deepseek-coder:6.7b (Yerel)</option>
                    <option value="Qwen2.5-Coder-14B">Qwen2.5-Coder-14B (Yerel)</option>
                  </>
                )}
              </optgroup>
              <optgroup label="API Sağlayıcıları (API Anahtarı ile)">
                {blazeCapabilities && blazeCapabilities.apiModels.length > 0 ? (
                  blazeCapabilities.apiModels.map((m) => (
                    <option key={m.id} value={m.id}>
                      {m.displayName}
                    </option>
                  ))
                ) : (
                  <>
                    <option value="gemini-2.5-pro-api" disabled>
                      Gemini API (API Anahtarı Yok)
                    </option>
                    <option value="openai-gpt-api" disabled>
                      OpenAI / Uyumlu API (API Anahtarı Yok)
                    </option>
                  </>
                )}
              </optgroup>
            </select>

            <select
              aria-label="BlazeAI müdahale izin seviyesi"
              value={permissionLevel}
              onChange={(e) => onChangePermissionLevel(Number(e.target.value) as AiPermissionLevel)}
              className="max-w-[142px] px-1.5 py-0.5 text-[10.5px] bg-[#181818] border border-[#303338] rounded-sm text-[#B8BCC4] truncate focus:outline-none focus:border-[#3B6EA5]"
            >
              {([0, 1, 2, 3, 4] as AiPermissionLevel[]).map((lvl) => (
                <option key={lvl} value={lvl}>
                  {PERMISSION_LABELS[lvl]}
                </option>
              ))}
            </select>
          </div>
        </div>

        {/* Pending Diff Card OR Message Feed */}
        <div className="flex-1 overflow-y-auto p-2 space-y-1.5 text-xs">
          {/* Quick Action Prompts */}
          <div className="flex flex-wrap items-center gap-1 pb-0.5">
            {[
              'Login ekranındaki butonu mavi yap ve ortala.',
              'Şifre giriş alanı ekle.',
              'SolarUI modern temaya geçir.',
            ].map((sample) => (
              <button
                key={sample}
                type="button"
                onClick={() => onSendAiPrompt(sample)}
                className="px-2 py-0.5 rounded-sm bg-[#232529] hover:bg-[#2B2E33] border border-[#303338] text-[10.5px] text-[#B8BCC4] whitespace-nowrap transition-colors cursor-pointer"
              >
                {sample}
              </button>
            ))}
          </div>

          {/* Pending Approval Box */}
          {pendingPatch && (
            <div className="p-2 rounded-sm bg-[#212428] border border-[#3C5244] space-y-1.5">
              <div className="flex items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-[#86B390] font-medium text-[11px]">
                  <ShieldCheck className="w-3.5 h-3.5 shrink-0" />
                  <span>İzin bekleyen değişiklik ({pendingPatch.targetFilePath})</span>
                </div>
                <span className="text-[10px] font-mono text-[#858992]">{pendingPatch.modelName}</span>
              </div>

              <div className="text-[11px] text-[#E2E4E8]">&ldquo;{pendingPatch.prompt}&rdquo;</div>
              <div className="text-[10.5px] text-[#9DA1AA]">{pendingPatch.summary}</div>

              <div className="flex items-center gap-1.5 pt-0.5">
                <button
                  type="button"
                  onClick={() => setShowDiffModal(true)}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-sm bg-[#2B2E33] hover:bg-[#353940] border border-[#3A3E46] text-[#DCDFE6] text-[10.5px] font-medium transition-colors cursor-pointer"
                >
                  <Eye className="w-3 h-3" />
                  Diff Göster
                </button>
                <button
                  type="button"
                  onClick={onApprovePatch}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-sm bg-[#2B5B84] hover:bg-[#336996] text-[#E8ECEF] text-[10.5px] font-medium transition-colors cursor-pointer"
                >
                  <Check className="w-3 h-3" />
                  Onayla
                </button>
                <button
                  type="button"
                  onClick={onRejectPatch}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-sm bg-[#2E2426] hover:bg-[#3D2C2F] border border-[#4A3337] text-[#D8A8A8] text-[10.5px] font-medium transition-colors cursor-pointer"
                >
                  <X className="w-3 h-3" />
                  Reddet
                </button>
              </div>
            </div>
          )}

          {/* Recent Local AI Responses */}
          <div className="space-y-1">
            {aiMessages.slice(-4).map((msg) => (
              <div
                key={msg.id}
                className={`px-2 py-1.5 rounded-sm text-[11px] leading-relaxed ${
                  msg.role === 'user'
                    ? 'bg-[#242830] text-[#E2E4E8]'
                    : 'bg-[#18191B] border border-[#27292E] text-[#B8BCC4]'
                }`}
              >
                <span className="font-medium text-[10.5px] text-[#8A99AD] mr-1.5">
                  {msg.role === 'user' ? 'Sen:' : `${msg.personaName || aiModel}:`}
                </span>
                {msg.text}
              </div>
            ))}
          </div>
        </div>

        {/* BlazeAI Input Bar */}
        <form
          onSubmit={handlePromptSubmit}
          className="p-1.5 bg-[#18191B] border-t border-[#2B2D30] flex items-center gap-1.5 shrink-0"
        >
          <input
            type="text"
            value={promptInput}
            onChange={(e) => setPromptInput(e.target.value)}
            placeholder="Yerel BlazeAI modeline görev verin..."
            aria-label="BlazeAI görev istemi"
            className="flex-1 px-2 py-1 text-[11.5px] bg-[#1E1F22] border border-[#303338] rounded-sm text-[#E2E4E8] placeholder-[#777B84] focus:outline-none focus:border-[#3B6EA5]"
          />
          {isAiStreaming && onCancelAiStream ? (
            <button
              type="button"
              data-testid="blazeai-stop-btn"
              onClick={onCancelAiStream}
              className="px-2.5 py-1 rounded-sm bg-[#6E2E35] hover:bg-[#823740] text-[#F2E9EA] text-[11.5px] font-medium inline-flex items-center gap-1 transition-colors shrink-0 cursor-pointer"
            >
              <Square className="w-3 h-3" />
              Durdur
            </button>
          ) : (
            <button
              type="submit"
              aria-label="BlazeAI komutunu gönder"
              className="px-2.5 py-1 rounded-sm bg-[#2B5B84] hover:bg-[#336996] text-[#E8ECEF] text-[11.5px] font-medium inline-flex items-center gap-1 transition-colors shrink-0 cursor-pointer"
            >
              <Send className="w-3 h-3" />
              Gönder
            </button>
          )}
        </form>
      </div>

      {/* UNIFIED DIFF INSPECTION MODAL */}
      {showDiffModal && pendingPatch && (
        <div
          role="dialog"
          aria-modal="true"
          aria-labelledby="diff-modal-title"
          className="fixed inset-0 z-50 bg-black/70 flex items-center justify-center p-4"
        >
          <div className="w-full max-w-3xl bg-[#1E1F22] border border-[#33363D] rounded-md shadow-2xl flex flex-col max-h-[80vh] overflow-hidden">
            <div className="px-4 py-3 bg-[#252526] border-b border-[#2F3136] flex items-center justify-between">
              <div>
                <h3 id="diff-modal-title" className="text-sm font-semibold text-[#E2E4E8]">
                  BlazeAI Değişiklik İncelemesi (Diff) — {pendingPatch.targetFilePath}
                </h3>
                <p className="text-xs text-[#8F939B] mt-0.5">{pendingPatch.summary}</p>
              </div>
              <button
                type="button"
                aria-label="Diff penceresini kapat"
                onClick={() => setShowDiffModal(false)}
                className="p-1 rounded-sm text-[#8F939B] hover:text-[#E2E4E8] cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <div className="flex-1 overflow-auto p-3.5 bg-[#181818] font-mono text-xs space-y-0.5">
              {pendingPatch.diffLines.map((line, i) => (
                <div
                  key={i}
                  className={`px-2 py-0.5 rounded-sm flex items-start gap-3 whitespace-pre ${
                    line.type === 'add'
                      ? 'bg-[#213126] text-[#98C3A1]'
                      : line.type === 'remove'
                        ? 'bg-[#332224] text-[#D29999]'
                        : 'text-[#8F939B]'
                  }`}
                >
                  <span className="w-5 text-right opacity-60 select-none shrink-0">
                    {line.newLineNumber || line.oldLineNumber || ''}
                  </span>
                  <span className="w-3 select-none shrink-0">
                    {line.type === 'add' ? '+' : line.type === 'remove' ? '-' : ' '}
                  </span>
                  <span>{line.content}</span>
                </div>
              ))}
            </div>

            <div className="px-4 py-2.5 bg-[#252526] border-t border-[#2F3136] flex items-center justify-end gap-2">
              <button
                type="button"
                onClick={() => {
                  setShowDiffModal(false);
                  onRejectPatch();
                }}
                className="px-3 py-1.5 rounded-sm bg-[#2E2426] hover:bg-[#3D2C2F] border border-[#4A3337] text-[#D8A8A8] text-xs font-medium cursor-pointer"
              >
                Değişiklikleri Reddet
              </button>
              <button
                type="button"
                onClick={() => {
                  setShowDiffModal(false);
                  onApprovePatch();
                }}
                className="px-3.5 py-1.5 rounded-sm bg-[#2B5B84] hover:bg-[#336996] text-[#E8ECEF] text-xs font-medium cursor-pointer"
              >
                Git Checkpoint Al &amp; Uygula
              </button>
            </div>
          </div>
        </div>
      )}
    </section>
  );
};
