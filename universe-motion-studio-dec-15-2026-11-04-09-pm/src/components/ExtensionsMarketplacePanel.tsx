import React, { useEffect, useState } from 'react';
import { CheckCircle2, Download, Play, Puzzle, RefreshCw, Trash2 } from 'lucide-react';
import {
  CatalogPluginPack,
  DiscoveredPlugin,
  formatStudioError,
  isTauriRuntime,
  studioApi,
} from '../engine/tauriBridge';

interface ExtensionsMarketplacePanelProps {
  workspaceRoot?: string;
  onLog?: (level: 'info' | 'success' | 'warn' | 'error', msg: string) => void;
  onPluginsChanged?: () => void;
  onExecutePluginCommand?: (commandId: string, pluginName: string) => void;
}

export const ExtensionsMarketplacePanel: React.FC<ExtensionsMarketplacePanelProps> = ({
  workspaceRoot,
  onLog,
  onPluginsChanged,
  onExecutePluginCommand,
}) => {
  const [filter, setFilter] = useState('');
  const [installed, setInstalled] = useState<DiscoveredPlugin[]>([]);
  const [catalog, setCatalog] = useState<CatalogPluginPack[]>([]);
  const [busyId, setBusyId] = useState<string | null>(null);

  const reloadAll = async () => {
    if (!isTauriRuntime()) return;
    try {
      const [inst, cat] = await Promise.all([
        studioApi.pluginsList(workspaceRoot),
        studioApi.pluginsCatalogList(workspaceRoot),
      ]);
      setInstalled(inst);
      setCatalog(cat);
    } catch {
      // ignore
    }
  };

  useEffect(() => {
    void reloadAll();
  }, [workspaceRoot]);

  const term = filter.trim().toLowerCase();
  const filteredInstalled = installed.filter(
    (p) =>
      !term ||
      `${p.manifest.name} ${p.manifest.description} ${p.manifest.id}`.toLowerCase().includes(term)
  );
  const filteredCatalog = catalog.filter(
    (c) =>
      !c.installed &&
      (!term ||
        `${c.manifest.name} ${c.manifest.description} ${c.category}`.toLowerCase().includes(term))
  );

  const handleInstall = async (pluginId: string, name: string) => {
    if (!isTauriRuntime() || busyId) return;
    setBusyId(pluginId);
    try {
      await studioApi.pluginsInstallCatalog(pluginId);
      onLog?.('success', `Eklenti kuruldu: ${name}`);
      await reloadAll();
      onPluginsChanged?.();
    } catch (err) {
      onLog?.('error', `Eklenti kurulamadı: ${formatStudioError(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleToggle = async (pluginId: string, enabled: boolean) => {
    if (!isTauriRuntime() || busyId) return;
    setBusyId(pluginId);
    try {
      await studioApi.pluginsToggle(pluginId, enabled);
      await reloadAll();
      onPluginsChanged?.();
    } catch (err) {
      onLog?.('error', `Eklenti durumu güncellenemedi: ${formatStudioError(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  const handleUninstall = async (pluginId: string, name: string) => {
    if (!isTauriRuntime() || busyId) return;
    setBusyId(pluginId);
    try {
      await studioApi.pluginsUninstallGlobal(pluginId);
      onLog?.('warn', `Eklenti kaldırıldı: ${name}`);
      await reloadAll();
      onPluginsChanged?.();
    } catch (err) {
      onLog?.('error', `Eklenti kaldırılamadı: ${formatStudioError(err)}`);
    } finally {
      setBusyId(null);
    }
  };

  return (
    <div data-testid="extensions-marketplace-panel" className="flex-1 flex flex-col min-h-0 text-xs">
      <div className="px-2.5 py-1.5 border-b border-[#2B2D30] flex items-center justify-between">
        <span className="text-[11px] font-semibold uppercase tracking-wide text-[#9DA1AA]">
          Eklentiler
        </span>
        <button
          type="button"
          onClick={() => {
            void reloadAll();
            onPluginsChanged?.();
          }}
          title="Eklentileri Yenile"
          className="p-0.5 text-[#8F939B] hover:text-[#E2E4E8] cursor-pointer"
        >
          <RefreshCw className="w-3.5 h-3.5" />
        </button>
      </div>

      <div className="p-2 border-b border-[#2B2D30]">
        <input
          type="text"
          data-testid="extensions-search-input"
          value={filter}
          onChange={(e) => setFilter(e.target.value)}
          placeholder="Eklenti marketinde ara..."
          className="w-full bg-[#141518] border border-[#32353D] rounded-sm px-2 py-1 text-[11.5px] text-[#E2E4E8] placeholder-[#727782] focus:outline-none focus:border-[#3B6EA5]"
        />
      </div>

      <div className="flex-1 overflow-y-auto p-2 space-y-3">
        <div className="space-y-1.5">
          <div
            data-testid="installed-plugins-count"
            data-count={filteredInstalled.length}
            className="text-[10.5px] font-semibold uppercase text-[#8A909B]"
          >
            Kurulu ({filteredInstalled.length})
          </div>
          {filteredInstalled.length === 0 ? (
            <div className="p-2 rounded-sm bg-[#18191C] border border-[#262930] text-[11px] text-[#7D828C]">
              Kurulu eklenti yok. Aşağıdaki katalogdan tek tıkla kurabilirsiniz.
            </div>
          ) : (
            filteredInstalled.map((pl) => (
              <div
                key={pl.manifest.id}
                className="p-2 rounded-sm bg-[#18191C] border border-[#2A2D35] space-y-1.5"
              >
                <div className="flex items-center justify-between gap-1">
                  <span className="inline-flex items-center gap-1.5 font-medium text-[#E2E4E8] truncate">
                    <Puzzle className="w-3.5 h-3.5 text-[#7CA7D9] shrink-0" />
                    <span className="truncate">{pl.manifest.name}</span>
                  </span>
                  <span className="font-mono text-[10px] text-[#848994]">
                    v{pl.manifest.version}
                  </span>
                </div>
                <p className="text-[10.5px] text-[#9DA1AA] leading-snug">
                  {pl.manifest.description}
                </p>
                <div className="flex items-center justify-between gap-1 pt-0.5">
                  <button
                    type="button"
                    disabled={busyId === pl.manifest.id}
                    onClick={() => void handleToggle(pl.manifest.id, !pl.enabled)}
                    className={`px-2 py-0.5 rounded-sm text-[10px] font-medium cursor-pointer ${
                      pl.enabled
                        ? 'bg-[#1F3828] border border-[#356244] text-[#98C3A1]'
                        : 'bg-[#262930] border border-[#363A44] text-[#9DA1AA]'
                    }`}
                  >
                    {pl.enabled ? 'Etkin' : 'Devre Dışı'}
                  </button>
                  {pl.source === 'global' && (
                    <button
                      type="button"
                      disabled={busyId === pl.manifest.id}
                      onClick={() => void handleUninstall(pl.manifest.id, pl.manifest.name)}
                      title="Eklentiyi Kaldır"
                      className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-sm text-[10px] text-[#D8A8A8] hover:bg-[#352326] cursor-pointer"
                    >
                      <Trash2 className="w-3 h-3" />
                      Kaldır
                    </button>
                  )}
                </div>
                {pl.enabled &&
                  pl.manifest.contributedCommands.length > 0 &&
                  onExecutePluginCommand && (
                    <div className="pt-1 border-t border-[#252830] flex flex-wrap gap-1">
                      {pl.manifest.contributedCommands.map((cmdId) => (
                        <button
                          key={cmdId}
                          type="button"
                          data-testid={`plugin-run-${cmdId}`}
                          onClick={() => onExecutePluginCommand(cmdId, pl.manifest.name)}
                          className="inline-flex items-center gap-1 px-1.5 py-0.5 rounded-sm bg-[#222834] hover:bg-[#2B5B84] border border-[#323A4A] text-[10px] font-mono text-[#B7D0EC] hover:text-white cursor-pointer"
                        >
                          <Play className="w-2.5 h-2.5" />
                          {cmdId}
                        </button>
                      ))}
                    </div>
                  )}
              </div>
            ))
          )}
        </div>

        <div className="space-y-1.5">
          <div className="text-[10.5px] font-semibold uppercase text-[#8A909B]">
            Popüler &amp; Önerilen ({filteredCatalog.length})
          </div>
          {filteredCatalog.map((pack) => (
            <div
              key={pack.manifest.id}
              data-testid={`catalog-pack-${pack.manifest.id}`}
              className="p-2 rounded-sm bg-[#18191C] border border-[#262930] space-y-1.5"
            >
              <div className="flex items-center justify-between gap-1">
                <span className="font-medium text-[#E2E4E8] truncate">{pack.manifest.name}</span>
                <span className="text-[10px] text-[#7CA7D9] shrink-0">{pack.category}</span>
              </div>
              <p className="text-[10.5px] text-[#9DA1AA] leading-snug">
                {pack.manifest.description}
              </p>
              <div className="flex items-center justify-between pt-0.5">
                <span className="inline-flex items-center gap-1 text-[10px] text-[#73A37E]">
                  <CheckCircle2 className="w-3 h-3" />
                  {pack.manifest.author}
                </span>
                <button
                  type="button"
                  data-testid={`install-pack-${pack.manifest.id}`}
                  disabled={busyId === pack.manifest.id}
                  onClick={() => void handleInstall(pack.manifest.id, pack.manifest.name)}
                  className="inline-flex items-center gap-1 px-2 py-0.5 rounded-sm bg-[#2B5B84] hover:bg-[#336996] text-white text-[10.5px] font-medium cursor-pointer"
                >
                  <Download className="w-3 h-3" />
                  Kur
                </button>
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
};
