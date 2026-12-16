import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Command, FileCode2, Search, X } from 'lucide-react';
import { ProjectFile } from '../types/ide';

export interface PaletteCommand {
  id: string;
  category: string;
  label: string;
  shortcut?: string;
  action: () => void;
}

interface CommandPaletteModalProps {
  isOpen: boolean;
  initialMode: 'commands' | 'files';
  files: ProjectFile[];
  commands: PaletteCommand[];
  onSelectFile: (filePath: string) => void;
  onClose: () => void;
}

export const CommandPaletteModal: React.FC<CommandPaletteModalProps> = ({
  isOpen,
  initialMode,
  files,
  commands,
  onSelectFile,
  onClose,
}) => {
  const [query, setQuery] = useState(initialMode === 'commands' ? '>' : '');
  const [activeIndex, setActiveIndex] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!isOpen) return;
    setQuery(initialMode === 'commands' ? '>' : '');
    setActiveIndex(0);
    setTimeout(() => inputRef.current?.focus(), 10);
  }, [isOpen, initialMode]);

  const isCommandMode = query.startsWith('>');
  const term = (isCommandMode ? query.slice(1) : query).trim().toLowerCase();

  const items = useMemo(() => {
    if (isCommandMode) {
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
    return files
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
  }, [isCommandMode, commands, files, term, onSelectFile, onClose]);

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
          {isCommandMode ? (
            <Command className="w-4 h-4 text-[#7CA7D9] shrink-0" />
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
            placeholder="Dosya adı yazın veya '>' ile komut arayın..."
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
