import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Braces, Command, FileCode2, Hash, Search, X } from 'lucide-react';
import { SyntaxSymbol, isTauriRuntime, studioApi } from '../engine/tauriBridge';
import { ProjectFile } from '../types/ide';

export interface PaletteCommand {
  id: string;
  category: string;
  label: string;
  shortcut?: string;
  action: () => void;
}

export type PaletteMode = 'commands' | 'files' | 'symbols' | 'line';

interface CommandPaletteModalProps {
  isOpen: boolean;
  initialMode: PaletteMode;
  workspaceRoot?: string;
  activeFile?: ProjectFile;
  files: ProjectFile[];
  commands: PaletteCommand[];
  onSelectFile: (filePath: string) => void;
  onJumpToLine: (line: number) => void;
  onClose: () => void;
}

function flattenSymbols(list: SyntaxSymbol[], out: SyntaxSymbol[] = []): SyntaxSymbol[] {
  for (const s of list) {
    out.push(s);
    if (s.children && s.children.length > 0) flattenSymbols(s.children, out);
  }
  return out;
}

export const CommandPaletteModal: React.FC<CommandPaletteModalProps> = ({
  isOpen,
  initialMode,
  workspaceRoot,
  activeFile,
  files,
  commands,
  onSelectFile,
  onJumpToLine,
  onClose,
}) => {
  const prefixForMode = (m: PaletteMode) =>
    m === 'commands' ? '>' : m === 'symbols' ? '@' : m === 'line' ? ':' : '';

  const [query, setQuery] = useState(() => prefixForMode(initialMode));
  const [activeIndex, setActiveIndex] = useState(0);
  const [symbols, setSymbols] = useState<SyntaxSymbol[]>([]);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    setQuery(prefixForMode(initialMode));
    setActiveIndex(0);
    setTimeout(() => inputRef.current?.focus(), 10);
  }, [isOpen, initialMode]);

  useEffect(() => {
    if (!isOpen || !activeFile || !isTauriRuntime()) {
      setSymbols([]);
      return;
    }
    let cancelled = false;
    void studioApi
      .syntaxParse(workspaceRoot, activeFile.path, activeFile.content)
      .then((snap) => {
        if (!cancelled && snap) {
          setSymbols(flattenSymbols(snap.symbols));
        }
      })
      .catch(() => {
        if (!cancelled) setSymbols([]);
      });
    return () => {
      cancelled = true;
    };
  }, [isOpen, workspaceRoot, activeFile]);

  const items = useMemo(() => {
    if (query.startsWith('>')) {
      const term = query.slice(1).trim().toLowerCase();
      return commands
        .filter((c) => !term || `${c.category} ${c.label}`.toLowerCase().includes(term))
        .map((c) => ({
          key: `cmd-${c.id}`,
          title: `${c.category}: ${c.label}`,
          subtitle: c.shortcut || '',
          kind: 'command' as const,
          run: () => {
            onClose();
            c.action();
          },
        }));
    }

    if (query.startsWith(':')) {
      const num = Number.parseInt(query.slice(1).trim(), 10);
      const validLine = Number.isFinite(num) && num > 0 ? num : 1;
      return [
        {
          key: `line-${validLine}`,
          title: `${validLine}. satıra git (${activeFile?.name || 'aktif dosya'})`,
          subtitle: 'Enter ile atla',
          kind: 'line' as const,
          run: () => {
            onClose();
            onJumpToLine(validLine);
          },
        },
      ];
    }

    if (query.startsWith('@')) {
      const term = query.slice(1).trim().toLowerCase();
      return symbols
        .filter((s) => !term || `${s.name} ${s.kind}`.toLowerCase().includes(term))
        .map((s, i) => ({
          key: `sym-${s.name}-${s.startLine}-${i}`,
          title: `${s.name} (${s.kind})`,
          subtitle: `Satır ${s.startLine}`,
          kind: 'symbol' as const,
          run: () => {
            onClose();
            onJumpToLine(s.startLine);
          },
        }));
    }

    const term = query.trim().toLowerCase();
    const helperItems =
      term.length === 0
        ? [
            {
              key: 'hint-cmd',
              title: '> Komutları Göster ve Çalıştır',
              subtitle: 'Ctrl+Shift+P',
              kind: 'command' as const,
              run: () => setQuery('>'),
            },
            {
              key: 'hint-sym',
              title: '@ Editördeki Sembole Git (Tree-sitter AST)',
              subtitle: 'Ctrl+Shift+O',
              kind: 'symbol' as const,
              run: () => setQuery('@'),
            },
            {
              key: 'hint-line',
              title: ': Satır Numarasına Git',
              subtitle: 'Ctrl+G',
              kind: 'line' as const,
              run: () => setQuery(':'),
            },
          ]
        : [];

    const fileItems = files
      .filter((f) => !term || f.path.toLowerCase().includes(term))
      .map((f) => ({
        key: `file-${f.path}`,
        title: f.name,
        subtitle: f.path,
        kind: 'file' as const,
        run: () => {
          onSelectFile(f.path);
          onClose();
        },
      }));

    return [...helperItems, ...fileItems];
  }, [query, commands, symbols, files, activeFile, onClose, onJumpToLine, onSelectFile]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query]);

  if (!isOpen) return null;

  return (
    <div
      data-testid="command-palette-overlay"
      onClick={onClose}
      className="fixed inset-0 z-50 bg-black/55 flex items-start justify-center pt-14 px-4"
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Komut Paleti ve Hızlı Dosya Açıcı"
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-2xl bg-[#1F2126] border border-[#353942] rounded-md shadow-2xl overflow-hidden"
      >
        <div className="flex items-center gap-2 px-3 py-2 bg-[#18191D] border-b border-[#2E3138]">
          {query.startsWith('>') ? (
            <Command className="w-4 h-4 text-[#7CA7D9] shrink-0" />
          ) : query.startsWith('@') ? (
            <Braces className="w-4 h-4 text-[#C792EA] shrink-0" />
          ) : query.startsWith(':') ? (
            <Hash className="w-4 h-4 text-[#89DDFF] shrink-0" />
          ) : (
            <Search className="w-4 h-4 text-[#8F939B] shrink-0" />
          )}
          <input
            ref={inputRef}
            data-testid="command-palette-input"
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape') {
                e.preventDefault();
                onClose();
              } else if (e.key === 'ArrowDown') {
                e.preventDefault();
                setActiveIndex((i) => (items.length ? (i + 1) % items.length : 0));
              } else if (e.key === 'ArrowUp') {
                e.preventDefault();
                setActiveIndex((i) => (items.length ? (i - 1 + items.length) % items.length : 0));
              } else if (e.key === 'Enter' && items[activeIndex]) {
                e.preventDefault();
                items[activeIndex].run();
              }
            }}
            placeholder="Dosya adı yazın · '>' komut · '@' sembol · ':' satır numarası..."
            className="flex-1 bg-transparent text-xs text-[#E2E4E8] placeholder-[#7B808A] focus:outline-none font-mono"
          />
          <button
            type="button"
            onClick={onClose}
            aria-label="Komut paletini kapat"
            className="p-0.5 text-[#8F939B] hover:text-[#E2E4E8] cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>

        <div className="max-h-80 overflow-y-auto py-1">
          {items.length === 0 ? (
            <div className="px-4 py-4 text-xs text-[#7D828C] text-center">
              Eşleşen sonuç bulunamadı.
            </div>
          ) : (
            items.map((item, idx) => (
              <button
                key={item.key}
                type="button"
                data-testid={`palette-item-${idx}`}
                onClick={item.run}
                onMouseEnter={() => setActiveIndex(idx)}
                className={`w-full px-3 py-1.5 flex items-center justify-between gap-3 text-left text-xs transition-colors cursor-pointer ${
                  idx === activeIndex
                    ? 'bg-[#2B5B84] text-[#FFFFFF]'
                    : 'text-[#D0D4DC] hover:bg-[#282B32]'
                }`}
              >
                <span className="inline-flex items-center gap-2 truncate">
                  {item.kind === 'file' ? (
                    <FileCode2 className="w-3.5 h-3.5 opacity-75 shrink-0" />
                  ) : item.kind === 'symbol' ? (
                    <Braces className="w-3.5 h-3.5 opacity-75 shrink-0" />
                  ) : item.kind === 'line' ? (
                    <Hash className="w-3.5 h-3.5 opacity-75 shrink-0" />
                  ) : (
                    <Command className="w-3.5 h-3.5 opacity-75 shrink-0" />
                  )}
                  <span className="truncate">{item.title}</span>
                </span>
                {item.subtitle && (
                  <span
                    className={`text-[10.5px] font-mono shrink-0 ${
                      idx === activeIndex ? 'text-[#DCEBFA]' : 'text-[#848994]'
                    }`}
                  >
                    {item.subtitle}
                  </span>
                )}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
};
