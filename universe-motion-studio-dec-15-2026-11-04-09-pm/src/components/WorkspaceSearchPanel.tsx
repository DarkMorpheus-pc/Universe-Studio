import React, { useEffect, useRef, useState } from 'react';
import { ChevronDown, ChevronRight, FileCode2, ReplaceAll, Search } from 'lucide-react';
import {
  WorkspaceSearchMatch,
  formatStudioError,
  isTauriRuntime,
  studioApi,
} from '../engine/tauriBridge';
import { ActiveProject } from '../types/ide';

interface WorkspaceSearchPanelProps {
  project: ActiveProject;
  initialShowReplace?: boolean;
  onJumpToMatch: (relativePath: string, line: number) => void;
  onAfterReplace?: () => void;
  onLog?: (level: 'info' | 'success' | 'warn' | 'error', msg: string) => void;
}

export const WorkspaceSearchPanel: React.FC<WorkspaceSearchPanelProps> = ({
  project,
  initialShowReplace = false,
  onJumpToMatch,
  onAfterReplace,
  onLog,
}) => {
  const [query, setQuery] = useState('');
  const [replacement, setReplacement] = useState('');
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [showReplace, setShowReplace] = useState(initialShowReplace);
  const [results, setResults] = useState<WorkspaceSearchMatch[]>([]);
  const [searching, setSearching] = useState(false);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const searchSeqRef = useRef(0);

  useEffect(() => {
    setShowReplace(initialShowReplace);
  }, [initialShowReplace]);

  const runSearch = async (q = query, cs = caseSensitive) => {
    const seq = ++searchSeqRef.current;
    const trimmed = q.trim();
    if (!trimmed) {
      setResults([]);
      setStatusMsg(null);
      setSearching(false);
      return;
    }
    setSearching(true);
    setStatusMsg(null);
    try {
      if (project.diskRootPath && isTauriRuntime()) {
        const hits = await studioApi.searchInFiles(project.diskRootPath, trimmed, cs, 300);
        if (searchSeqRef.current !== seq) return;
        setResults(hits);
        setStatusMsg(`${hits.length} eşleşme bulundu.`);
      } else {
        const needle = cs ? trimmed : trimmed.toLowerCase();
        const localHits: WorkspaceSearchMatch[] = [];
        for (const f of project.files) {
          const lines = f.content.split('\n');
          for (let i = 0; i < lines.length; i++) {
            const hay = cs ? lines[i] : lines[i].toLowerCase();
            const pos = hay.indexOf(needle);
            if (pos !== -1) {
              localHits.push({
                path: f.path,
                line: i + 1,
                column: pos + 1,
                preview: lines[i].trim().slice(0, 160),
              });
            }
          }
        }
        if (searchSeqRef.current !== seq) return;
        setResults(localHits);
        setStatusMsg(`${localHits.length} eşleşme bulundu.`);
      }
    } catch (err) {
      if (searchSeqRef.current !== seq) return;
      setStatusMsg(`Arama hatası: ${formatStudioError(err)}`);
    } finally {
      if (searchSeqRef.current === seq) {
        setSearching(false);
      }
    }
  };

  const handleReplaceAll = async () => {
    const trimmed = query.trim();
    if (!trimmed) return;
    if (project.diskRootPath && isTauriRuntime()) {
      try {
        const res = await studioApi.replaceInFiles(
          project.diskRootPath,
          trimmed,
          replacement,
          caseSensitive
        );
        const msg = `${res.filesModified} dosyada ${res.replacementsCount} değişiklik uygulandı.`;
        setStatusMsg(msg);
        onLog?.('success', msg);
        onAfterReplace?.();
        await runSearch(trimmed, caseSensitive);
      } catch (err) {
        setStatusMsg(`Değiştirme hatası: ${formatStudioError(err)}`);
      }
    }
  };

  return (
    <div data-testid="workspace-search-panel" className="flex-1 flex flex-col min-h-0 text-xs">
      <div className="px-2.5 py-1.5 border-b border-[#2B2D30] flex items-center justify-between">
        <span className="text-[11px] font-semibold uppercase tracking-wide text-[#9DA1AA]">
          Dosyalarda Ara
        </span>
      </div>

      <div className="p-2 space-y-1.5 border-b border-[#2B2D30]">
        <div className="flex items-start gap-1">
          <button
            type="button"
            onClick={() => setShowReplace((v) => !v)}
            title="Değiştirme alanını aç/kapa"
            className="mt-1 p-0.5 text-[#8F939B] hover:text-[#E2E4E8] cursor-pointer"
          >
            {showReplace ? <ChevronDown className="w-3.5 h-3.5" /> : <ChevronRight className="w-3.5 h-3.5" />}
          </button>

          <div className="flex-1 space-y-1.5 min-w-0">
            <div className="flex items-center bg-[#141518] border border-[#32353D] rounded-sm px-1.5 py-1 focus-within:border-[#3B6EA5]">
              <input
                type="text"
                data-testid="workspace-search-input"
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  void runSearch(e.target.value, caseSensitive);
                }}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') void runSearch();
                }}
                placeholder="Dosyalarda ara..."
                className="flex-1 bg-transparent text-[11.5px] text-[#E2E4E8] placeholder-[#727782] focus:outline-none min-w-0"
              />
              <button
                type="button"
                onClick={() => {
                  const next = !caseSensitive;
                  setCaseSensitive(next);
                  void runSearch(query, next);
                }}
                title="Büyük/küçük harf duyarlı (Aa)"
                className={`px-1 py-0.5 rounded-sm text-[10px] font-mono cursor-pointer ${
                  caseSensitive ? 'bg-[#2B5B84] text-white' : 'text-[#8F939B] hover:text-[#E2E4E8]'
                }`}
              >
                Aa
              </button>
              <button
                type="button"
                onClick={() => void runSearch()}
                title="Şimdi Ara"
                className="p-0.5 ml-0.5 text-[#8F939B] hover:text-[#E2E4E8] cursor-pointer"
              >
                <Search className="w-3 h-3" />
              </button>
            </div>

            {showReplace && (
              <div className="flex items-center gap-1">
                <input
                  type="text"
                  data-testid="workspace-replace-input"
                  value={replacement}
                  onChange={(e) => setReplacement(e.target.value)}
                  placeholder="Yeni metin (Değiştir)..."
                  className="flex-1 bg-[#141518] border border-[#32353D] rounded-sm px-1.5 py-1 text-[11.5px] text-[#E2E4E8] placeholder-[#727782] focus:outline-none focus:border-[#3B6EA5] min-w-0"
                />
                <button
                  type="button"
                  data-testid="workspace-replace-all-btn"
                  disabled={!project.diskRootPath || !query.trim()}
                  onClick={() => void handleReplaceAll()}
                  title="Tüm Dosyalarda Değiştir"
                  className="inline-flex items-center gap-1 px-2 py-1 rounded-sm bg-[#2B5B84] hover:bg-[#336996] disabled:opacity-40 text-white text-[10.5px] cursor-pointer shrink-0"
                >
                  <ReplaceAll className="w-3 h-3" />
                  Tümü
                </button>
              </div>
            )}
          </div>
        </div>

        {statusMsg && (
          <div className="text-[10.5px] text-[#8A909B] px-1">
            {searching ? 'Aranıyor...' : statusMsg}
          </div>
        )}
      </div>

      <div className="flex-1 overflow-y-auto p-1.5 space-y-1">
        {results.map((hit, idx) => (
          <button
            key={`${hit.path}:${hit.line}:${idx}`}
            type="button"
            data-testid={`search-hit-${idx}`}
            onClick={() => onJumpToMatch(hit.path, hit.line)}
            className="w-full text-left p-1.5 rounded-sm bg-[#18191C] hover:bg-[#23262D] border border-[#262930] space-y-0.5 cursor-pointer"
          >
            <div className="flex items-center justify-between gap-2 text-[11px]">
              <span className="inline-flex items-center gap-1 text-[#C8D6E5] font-medium truncate">
                <FileCode2 className="w-3 h-3 shrink-0 text-[#7CA7D9]" />
                <span className="truncate">{hit.path}</span>
              </span>
              <span className="font-mono text-[10px] text-[#858992] shrink-0">:{hit.line}</span>
            </div>
            <div className="font-mono text-[10.5px] text-[#9DA1AA] truncate">{hit.preview}</div>
          </button>
        ))}
      </div>
    </div>
  );
};
