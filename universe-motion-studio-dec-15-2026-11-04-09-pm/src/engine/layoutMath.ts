import { IdePreferences, MonoFontChoice, PanelLayoutSizes, UiFontChoice } from '../types/ide';

export const DEFAULT_PREFERENCES: IdePreferences = {
  uiFont: 'Google Sans Flex',
  monoFont: 'JetBrains Mono',
  editorFontSize: 12.5,
  snapToGrid: true,
};

export const DEFAULT_PANEL_LAYOUT: PanelLayoutSizes = {
  explorerWidth: 180,
  leftWorkspacePercent: 43,
  rightDockWidth: 248,
  toolboxHeightPercent: 42,
  bottomPanelHeight: 220,
  bottomLeftPercent: 56,
};

export function clamp(val: number, min: number, max: number): number {
  return Math.max(min, Math.min(max, val));
}

export function clampPanelLayout(next: Partial<PanelLayoutSizes>, current: PanelLayoutSizes): PanelLayoutSizes {
  const safe = (v: number | undefined, fallback: number) =>
    v !== undefined && Number.isFinite(v) ? v : fallback;

  return {
    explorerWidth: clamp(Math.round(safe(next.explorerWidth, current.explorerWidth)), 140, 420),
    leftWorkspacePercent: clamp(
      Number(safe(next.leftWorkspacePercent, current.leftWorkspacePercent).toFixed(2)),
      22,
      76
    ),
    rightDockWidth: clamp(Math.round(safe(next.rightDockWidth, current.rightDockWidth)), 190, 460),
    toolboxHeightPercent: clamp(
      Number(safe(next.toolboxHeightPercent, current.toolboxHeightPercent).toFixed(2)),
      18,
      78
    ),
    bottomPanelHeight: clamp(
      Math.round(safe(next.bottomPanelHeight, current.bottomPanelHeight)),
      120,
      480
    ),
    bottomLeftPercent: clamp(
      Number(safe(next.bottomLeftPercent, current.bottomLeftPercent).toFixed(2)),
      25,
      75
    ),
  };
}

export function resolveUiFontStack(choice: UiFontChoice): string {
  switch (choice) {
    case 'Google Sans Flex':
      return '"Google Sans Flex", "Plus Jakarta Sans", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif';
    case 'Plus Jakarta Sans':
      return '"Plus Jakarta Sans", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif';
    case 'DM Sans':
      return '"DM Sans", -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif';
    case 'System UI':
      return '-apple-system, BlinkMacSystemFont, "Segoe UI", system-ui, sans-serif';
  }
}

export function resolveMonoFontStack(choice: MonoFontChoice): string {
  switch (choice) {
    case 'JetBrains Mono':
      return '"JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';
    case 'Fira Code':
      return '"Fira Code", ui-monospace, SFMono-Regular, Menlo, Consolas, monospace';
    case 'System Monospace':
      return 'ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace';
  }
}
