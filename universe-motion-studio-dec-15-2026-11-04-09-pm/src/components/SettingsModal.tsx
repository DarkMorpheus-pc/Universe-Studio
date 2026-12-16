import React from 'react';
import { RotateCcw, X } from 'lucide-react';
import { IdePreferences, MonoFontChoice, UiFontChoice } from '../types/ide';

interface SettingsModalProps {
  isOpen: boolean;
  onClose: () => void;
  preferences: IdePreferences;
  onUpdatePreferences: (next: Partial<IdePreferences>) => void;
  onResetLayout: () => void;
}

const UI_FONTS: Array<{ value: UiFontChoice; label: string }> = [
  { value: 'Google Sans Flex', label: 'Google Sans Flex (Varsayılan / Stok)' },
  { value: 'Plus Jakarta Sans', label: 'Plus Jakarta Sans' },
  { value: 'DM Sans', label: 'DM Sans' },
  { value: 'System UI', label: 'Sistem Arayüz Yazı Tipi (Segoe UI / San Francisco)' },
];

const MONO_FONTS: Array<{ value: MonoFontChoice; label: string }> = [
  { value: 'JetBrains Mono', label: 'JetBrains Mono (Varsayılan)' },
  { value: 'Fira Code', label: 'Fira Code' },
  { value: 'System Monospace', label: 'Sistem Monospace (Consolas / Menlo)' },
];

export const SettingsModal: React.FC<SettingsModalProps> = ({
  isOpen,
  onClose,
  preferences,
  onUpdatePreferences,
  onResetLayout,
}) => {
  if (!isOpen) return null;

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-labelledby="ide-settings-title"
      className="fixed inset-0 z-50 bg-black/65 flex items-center justify-center p-4"
    >
      <div className="w-full max-w-lg bg-[#1E1F22] border border-[#2F3136] rounded-md shadow-2xl overflow-hidden text-[#CCCCCC]">
        <div className="px-4 py-3 bg-[#252526] border-b border-[#2F3136] flex items-center justify-between">
          <div>
            <h2 id="ide-settings-title" className="text-sm font-semibold text-[#E2E4E8]">
              Ayarlar — Görünüm, Yazı Tipi ve Pencere Düzeni
            </h2>
            <p className="text-[11px] text-[#8A8E96] mt-0.5">
              Değişiklikler anında çalışma alanına uygulanır ve yerel olarak kaydedilir.
            </p>
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label="Ayarları kapat"
            className="p-1 rounded text-[#8A8E96] hover:text-[#E2E4E8] hover:bg-[#313338] transition-colors cursor-pointer"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-4 space-y-4 text-xs">
          {/* UI Font Family */}
          <div className="space-y-1.5">
            <label htmlFor="pref-ui-font" className="block font-medium text-[#D4D6DC]">
              Arayüz Yazı Tipi (UI Font Family)
            </label>
            <select
              id="pref-ui-font"
              value={preferences.uiFont}
              onChange={(e) => onUpdatePreferences({ uiFont: e.target.value as UiFontChoice })}
              className="w-full px-2.5 py-1.5 bg-[#181818] border border-[#33363C] rounded text-[#E2E4E8] focus:outline-none focus:border-[#3B6EA5]"
            >
              {UI_FONTS.map((f) => (
                <option key={f.value} value={f.value}>
                  {f.label}
                </option>
              ))}
            </select>
            <p className="text-[11px] text-[#858992]">
              Menüler, araç kutusu, proje ağacı ve özellikler tablosunda kullanılan stok yazı tipi.
            </p>
          </div>

          {/* Code Editor Font Family & Size */}
          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div className="sm:col-span-2 space-y-1.5">
              <label htmlFor="pref-mono-font" className="block font-medium text-[#D4D6DC]">
                Kod Editörü Yazı Tipi
              </label>
              <select
                id="pref-mono-font"
                value={preferences.monoFont}
                onChange={(e) => onUpdatePreferences({ monoFont: e.target.value as MonoFontChoice })}
                className="w-full px-2.5 py-1.5 bg-[#181818] border border-[#33363C] rounded text-[#E2E4E8] focus:outline-none focus:border-[#3B6EA5]"
              >
                {MONO_FONTS.map((f) => (
                  <option key={f.value} value={f.value}>
                    {f.label}
                  </option>
                ))}
              </select>
            </div>

            <div className="space-y-1.5">
              <label htmlFor="pref-font-size" className="block font-medium text-[#D4D6DC]">
                Kod Boyutu (px)
              </label>
              <input
                id="pref-font-size"
                type="number"
                min={11}
                max={18}
                step={0.5}
                value={preferences.editorFontSize}
                onChange={(e) =>
                  onUpdatePreferences({
                    editorFontSize: Math.max(11, Math.min(18, Number(e.target.value) || 12.5)),
                  })
                }
                className="w-full px-2.5 py-1.5 font-mono bg-[#181818] border border-[#33363C] rounded text-[#E2E4E8] focus:outline-none focus:border-[#3B6EA5]"
              />
            </div>
          </div>

          {/* Designer Grid Snap */}
          <div className="pt-2 border-t border-[#2A2C30] flex items-center justify-between">
            <div>
              <div className="font-medium text-[#D4D6DC]">Izgara Hizalama (8px Snap)</div>
              <div className="text-[11px] text-[#858992]">
                Görsel tasarımcıda bileşen taşırken ve boyutlandırırken 8px ızgaraya hizalar.
              </div>
            </div>
            <input
              type="checkbox"
              aria-label="Izgara hizalamayı etkinleştir"
              checked={preferences.snapToGrid}
              onChange={(e) => onUpdatePreferences({ snapToGrid: e.target.checked })}
              className="w-4 h-4 rounded accent-[#3B6EA5] cursor-pointer"
            />
          </div>

          {/* Window / Panel Layout Reset */}
          <div className="pt-2 border-t border-[#2A2C30] flex items-center justify-between gap-3">
            <div>
              <div className="font-medium text-[#D4D6DC]">Pencere ve Panel Boyutları</div>
              <div className="text-[11px] text-[#858992]">
                Tüm panelleri sınır ve köşelerinden sürükleyerek boyutlandırabilirsiniz.
              </div>
            </div>
            <button
              type="button"
              onClick={onResetLayout}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded bg-[#2A2D32] hover:bg-[#33373E] border border-[#383C44] text-[#D4D6DC] text-xs transition-colors whitespace-nowrap shrink-0 cursor-pointer"
            >
              <RotateCcw className="w-3.5 h-3.5" />
              Düzeni Sıfırla
            </button>
          </div>
        </div>

        <div className="px-4 py-2.5 bg-[#252526] border-t border-[#2F3136] flex justify-end">
          <button
            type="button"
            onClick={onClose}
            className="px-4 py-1.5 rounded bg-[#2B5B84] hover:bg-[#336996] text-white text-xs font-medium transition-colors cursor-pointer"
          >
            Tamam
          </button>
        </div>
      </div>
    </div>
  );
};
