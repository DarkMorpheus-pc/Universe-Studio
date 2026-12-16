import React, { useEffect, useState } from 'react';
import { Bug, Hammer, Play, Puzzle, RefreshCw, Square, StepForward } from 'lucide-react';
import {
  DiscoveredPlugin,
  isTauriRuntime,
  listenStudioEvent,
  studioApi,
  ToolchainEntry,
} from '../engine/tauriBridge';
import { ActiveProject } from '../types/ide';

interface Stage7ToolsPanelProps {
  project: ActiveProject;
}

export const Stage7ToolsPanel: React.FC<Stage7ToolsPanelProps> = ({ project }) => {
  const [subTab, setSubTab] = useState<'toolchain' | 'debug' | 'plugins'>('toolchain');

  // Toolchain state
  const [toolchains, setToolchains] = useState<ToolchainEntry[]>([]);
  const [taskOutput, setTaskOutput] = useState<string[]>([]);
  const [taskRunning, setTaskRunning] = useState(false);

  // Debugger (GDB/MI) state
  const [debugBin, setDebugBin] = useState('target/debug/app');
  const [debugSessionId, setDebugSessionId] = useState<string | null>(null);
  const [bpFile, setBpFile] = useState('src/main.rs');
  const [bpLine, setBpLine] = useState('1');
  const [debugLog, setDebugLog] = useState<string[]>([]);

  // Plugins state
  const [plugins, setPlugins] = useState<DiscoveredPlugin[]>([]);
  const [pluginError, setPluginError] = useState<string | null>(null);

  const loadToolchains = () => {
    if (!isTauriRuntime()) return;
    void studioApi.toolchainProbe().then(setToolchains).catch(() => {});
  };

  const loadPlugins = () => {
    if (!isTauriRuntime()) return;
    void studioApi.pluginsList(project.diskRootPath).then(setPlugins).catch(() => {});
  };

  useEffect(() => {
    loadToolchains();
    loadPlugins();
    if (!isTauriRuntime()) return;

    let unlistenTc: (() => void) | undefined;
    let unlistenDbg: (() => void) | undefined;

    void listenStudioEvent<{ taskId: string; stream: string; line: string }>(
      'toolchain://output',
      (ev) => {
        setTaskOutput((prev) => [...prev.slice(-120), `[${ev.stream}] ${ev.line}`]);
      }
    ).then((fn) => {
      unlistenTc = fn;
    });

    void listenStudioEvent<{ kind: string; sessionId: string; text?: string; reason?: string }>(
      'debugger://event',
      (ev) => {
        const msg =
          ev.kind === 'output'
            ? ev.text || ''
            : `[${ev.kind}] ${ev.reason || ''}`;
        if (msg.trim()) {
          setDebugLog((prev) => [...prev.slice(-120), msg]);
        }
        if (ev.kind === 'exited') {
          setDebugSessionId(null);
        }
      }
    ).then((fn) => {
      unlistenDbg = fn;
    });

    return () => {
      unlistenTc?.();
      unlistenDbg?.();
    };
  }, [project.diskRootPath]);

  const handleRunToolchain = async (task: 'build' | 'test') => {
    if (!project.diskRootPath || !isTauriRuntime() || taskRunning) return;
    setTaskRunning(true);
    setTaskOutput([`[Araç Zinciri] ${project.template.framework} (${task}) başlatılıyor...`]);
    try {
      const res = await studioApi.toolchainRunTask(
        project.diskRootPath,
        project.template.framework,
        task,
        `tc-${Date.now()}`
      );
      setTaskOutput((prev) => [
        ...prev,
        `[Bitti] ${res.commandDisplay} -> çıkış=${res.exitCode ?? 'yok'} (${res.durationMs} ms)`,
      ]);
    } catch (err) {
      setTaskOutput((prev) => [...prev, `[Hata] ${String(err)}`]);
    } finally {
      setTaskRunning(false);
    }
  };

  const handleStartGdb = async () => {
    if (!project.diskRootPath || !isTauriRuntime()) return;
    try {
      const info = await studioApi.debugStartSession(project.diskRootPath, debugBin, true);
      setDebugSessionId(info.sessionId);
      setDebugLog((prev) => [
        ...prev,
        `[GDB] Oturum açıldı: ${info.binaryPath} (${info.gdbPath})`,
      ]);
    } catch (err) {
      setDebugLog((prev) => [...prev, `[GDB Hata] ${String(err)}`]);
    }
  };

  const handleTogglePlugin = async (pluginId: string, nextEnabled: boolean) => {
    if (!isTauriRuntime()) return;
    setPluginError(null);
    try {
      await studioApi.pluginsToggle(pluginId, nextEnabled);
      loadPlugins();
    } catch (err) {
      setPluginError(`Eklenti durumu güncellenemedi: ${String(err)}`);
    }
  };

  return (
    <div data-testid="stage7-tools-panel" className="h-full flex flex-col bg-[#181818] text-[11px] text-[#C8CCD4] min-h-0">
      {/* Sub-navigation */}
      <div className="h-7 px-2 bg-[#1E1F22] border-b border-[#2B2D30] flex items-center gap-1.5 shrink-0">
        <button
          type="button"
          data-testid="s7-tab-toolchain"
          onClick={() => setSubTab('toolchain')}
          className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-sm cursor-pointer ${
            subTab === 'toolchain'
              ? 'bg-[#2B5B84] text-[#FFFFFF]'
              : 'bg-[#24262A] text-[#9DA1AA] hover:text-[#E2E4E8]'
          }`}
        >
          <Hammer className="w-3 h-3" />
          Araç Zinciri
        </button>
        <button
          type="button"
          data-testid="s7-tab-debug"
          onClick={() => setSubTab('debug')}
          className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-sm cursor-pointer ${
            subTab === 'debug'
              ? 'bg-[#2B5B84] text-[#FFFFFF]'
              : 'bg-[#24262A] text-[#9DA1AA] hover:text-[#E2E4E8]'
          }`}
        >
          <Bug className="w-3 h-3" />
          Hata Ayıklama (GDB)
        </button>
        <button
          type="button"
          data-testid="s7-tab-plugins"
          onClick={() => {
            setSubTab('plugins');
            loadPlugins();
          }}
          className={`inline-flex items-center gap-1 px-2 py-0.5 rounded-sm cursor-pointer ${
            subTab === 'plugins'
              ? 'bg-[#2B5B84] text-[#FFFFFF]'
              : 'bg-[#24262A] text-[#9DA1AA] hover:text-[#E2E4E8]'
          }`}
        >
          <Puzzle className="w-3 h-3" />
          Eklentiler ({plugins.length})
        </button>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto p-2 space-y-2 min-h-0">
        {subTab === 'toolchain' && (
          <>
            <div className="flex items-center justify-between gap-2 flex-wrap">
              <div className="flex items-center gap-1.5 flex-wrap">
                {toolchains.map((tc) => (
                  <span
                    key={tc.id}
                    data-testid={`tc-badge-${tc.id}`}
                    title={tc.version || 'Kurulu değil'}
                    className={`px-1.5 py-0.5 rounded-sm font-mono text-[10px] border ${
                      tc.available
                        ? 'bg-[#1D2B22] border-[#314E3A] text-[#98C3A1]'
                        : 'bg-[#222327] border-[#31343B] text-[#7D828C]'
                    }`}
                  >
                    {tc.name}
                  </span>
                ))}
              </div>
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  data-testid="tc-run-build"
                  disabled={!project.diskRootPath || taskRunning}
                  onClick={() => void handleRunToolchain('build')}
                  className="px-2 py-0.5 rounded-sm bg-[#2B5B84] hover:bg-[#336996] disabled:opacity-40 text-white text-[10.5px] cursor-pointer"
                >
                  Derle (Build)
                </button>
                <button
                  type="button"
                  data-testid="tc-run-test"
                  disabled={!project.diskRootPath || taskRunning}
                  onClick={() => void handleRunToolchain('test')}
                  className="px-2 py-0.5 rounded-sm bg-[#282B31] hover:bg-[#33373F] disabled:opacity-40 text-[#DCDFE6] border border-[#383C44] text-[10.5px] cursor-pointer"
                >
                  Testleri Çalıştır
                </button>
              </div>
            </div>

            <div className="p-1.5 rounded-sm bg-[#121316] border border-[#272A30] font-mono text-[10.5px] space-y-0.5 max-h-32 overflow-y-auto">
              {taskOutput.length === 0 ? (
                <div className="text-[#6F747D]">
                  Aktif çerçeve: {project.template.framework} · Derleme/test çalıştırmak için yukarıdaki düğmeleri kullanın.
                </div>
              ) : (
                taskOutput.map((line, i) => (
                  <div key={i} className="whitespace-pre-wrap break-all">
                    {line}
                  </div>
                ))
              )}
            </div>
          </>
        )}

        {subTab === 'debug' && (
          <>
            <div className="flex items-center gap-1.5 flex-wrap">
              <input
                type="text"
                value={debugBin}
                onChange={(e) => setDebugBin(e.target.value)}
                placeholder="Hedef binary (ör. target/debug/app)"
                aria-label="GDB hedef çalıştırılabilir dosya"
                className="px-2 py-0.5 bg-[#121316] border border-[#303338] rounded-sm text-[11px] font-mono text-[#E2E4E8] w-48"
              />
              {!debugSessionId ? (
                <button
                  type="button"
                  data-testid="gdb-start-btn"
                  disabled={!project.diskRootPath}
                  onClick={() => void handleStartGdb()}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-sm bg-[#2B5B84] hover:bg-[#336996] text-white text-[10.5px] cursor-pointer"
                >
                  <Play className="w-3 h-3" />
                  GDB Başlat
                </button>
              ) : (
                <>
                  <input
                    type="text"
                    value={bpFile}
                    onChange={(e) => setBpFile(e.target.value)}
                    className="px-1.5 py-0.5 bg-[#121316] border border-[#303338] rounded-sm text-[10.5px] font-mono w-28"
                  />
                  <input
                    type="number"
                    value={bpLine}
                    onChange={(e) => setBpLine(e.target.value)}
                    className="px-1.5 py-0.5 bg-[#121316] border border-[#303338] rounded-sm text-[10.5px] font-mono w-14"
                  />
                  <button
                    type="button"
                    onClick={() =>
                      void studioApi
                        .debugSetBreakpoint(debugSessionId, bpFile, Number(bpLine) || 1)
                        .then(() =>
                          setDebugLog((p) => [...p, `[GDB] Breakpoint: ${bpFile}:${bpLine}`])
                        )
                    }
                    className="px-2 py-0.5 rounded-sm bg-[#282B31] border border-[#383C44] text-[10.5px] cursor-pointer"
                  >
                    BP Ekle
                  </button>
                  <button
                    type="button"
                    onClick={() => void studioApi.debugRun(debugSessionId)}
                    className="px-2 py-0.5 rounded-sm bg-[#2B5B84] text-white text-[10.5px] cursor-pointer"
                  >
                    Çalıştır
                  </button>
                  <button
                    type="button"
                    onClick={() => void studioApi.debugStepOver(debugSessionId)}
                    className="inline-flex items-center gap-0.5 px-2 py-0.5 rounded-sm bg-[#282B31] border border-[#383C44] text-[10.5px] cursor-pointer"
                  >
                    <StepForward className="w-3 h-3" />
                    Adım
                  </button>
                  <button
                    type="button"
                    onClick={() => void studioApi.debugContinue(debugSessionId)}
                    className="px-2 py-0.5 rounded-sm bg-[#282B31] border border-[#383C44] text-[10.5px] cursor-pointer"
                  >
                    Devam
                  </button>
                  <button
                    type="button"
                    onClick={() =>
                      void studioApi
                        .debugStopSession(debugSessionId)
                        .then(() => setDebugSessionId(null))
                    }
                    className="inline-flex items-center gap-0.5 px-2 py-0.5 rounded-sm bg-[#6E2E35] text-white text-[10.5px] cursor-pointer"
                  >
                    <Square className="w-3 h-3" />
                    Durdur
                  </button>
                </>
              )}
            </div>
            <div className="p-1.5 rounded-sm bg-[#121316] border border-[#272A30] font-mono text-[10.5px] space-y-0.5 max-h-28 overflow-y-auto">
              {debugLog.length === 0 ? (
                <div className="text-[#6F747D]">GDB/MI oturumu hazır. Başlatmak için binary yolu girin.</div>
              ) : (
                debugLog.map((l, i) => <div key={i}>{l}</div>)
              )}
            </div>
          </>
        )}

        {subTab === 'plugins' && (
          <div className="space-y-1.5">
            <div className="flex items-center justify-between">
              <span className="text-[#9DA1AA]">
                Korumalı Eklenti Kaydı (~/.config/universe-studio/plugins &amp; .blaze/plugins)
              </span>
              <button
                type="button"
                onClick={loadPlugins}
                className="inline-flex items-center gap-1 px-2 py-0.5 rounded-sm bg-[#25272B] border border-[#32343A] text-[#C8CCD4] text-[10.5px] cursor-pointer"
              >
                <RefreshCw className="w-3 h-3" />
                Yenile
              </button>
            </div>
            {pluginError && (
              <div className="p-1.5 rounded-sm bg-[#332224] border border-[#4A3337] text-[#D8A8A8] text-[10.5px]">
                {pluginError}
              </div>
            )}
            {plugins.length === 0 ? (
              <div className="p-2 rounded-sm bg-[#121316] border border-[#272A30] text-[#7D828C]">
                Henüz kurulu eklenti bulunamadı.
              </div>
            ) : (
              plugins.map((pl) => (
                <div
                  key={pl.manifest.id}
                  data-testid={`plugin-item-${pl.manifest.id}`}
                  className="p-2 rounded-sm bg-[#1F2126] border border-[#2F333B] flex items-center justify-between gap-2"
                >
                  <div>
                    <div className="font-medium text-[#E2E4E8]">
                      {pl.manifest.name}{' '}
                      <span className="text-[10px] font-mono text-[#8A99AD]">
                        v{pl.manifest.version} ({pl.source})
                      </span>
                    </div>
                    <div className="text-[10.5px] text-[#9DA1AA]">{pl.manifest.description}</div>
                  </div>
                  <button
                    type="button"
                    data-testid={`plugin-toggle-${pl.manifest.id}`}
                    onClick={() => void handleTogglePlugin(pl.manifest.id, !pl.enabled)}
                    className={`px-2 py-0.5 rounded-sm text-[10.5px] font-medium cursor-pointer ${
                      pl.enabled
                        ? 'bg-[#213B2A] border border-[#356244] text-[#98C3A1]'
                        : 'bg-[#282B31] border border-[#383C44] text-[#9DA1AA]'
                    }`}
                  >
                    {pl.enabled ? 'Etkin' : 'Devre Dışı'}
                  </button>
                </div>
              ))
            )}
          </div>
        )}
      </div>
    </div>
  );
};
