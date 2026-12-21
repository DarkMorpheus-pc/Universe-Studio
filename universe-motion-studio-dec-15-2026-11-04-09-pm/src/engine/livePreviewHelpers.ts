import type { ProjectFile } from '../types/ide';

export type AssetPickerKind = 'image' | 'media' | 'any';

export interface AssetCompletionContext {
  kind: AssetPickerKind;
  needsQuotes: boolean;
  quoteChar: '"' | "'" | '';
  valuePrefix: string;
  replaceStartColumnOffset: number;
}

const IMAGE_EXTENSIONS = new Set([
  'png',
  'jpg',
  'jpeg',
  'gif',
  'webp',
  'svg',
  'avif',
  'bmp',
  'ico',
]);

const MEDIA_EXTENSIONS = new Set(['mp4', 'webm', 'mp3', 'wav', 'ogg', 'm4a']);

export function isHtmlFilePath(filePath: string): boolean {
  const lower = filePath.trim().toLowerCase();
  return lower.endsWith('.html') || lower.endsWith('.htm');
}

export function shouldRunSchemaSyncOnSave(content: string): boolean {
  return content.includes('@node');
}

export function isFreeformHtmlDocument(
  filePath: string,
  content: string,
  schemaNodeCount: number
): boolean {
  if (!isHtmlFilePath(filePath)) return false;
  if (schemaNodeCount <= 0) return true;
  return !content.includes('@node');
}

export function computeRelativeAssetPath(fromFileRelPath: string, toAssetRelPath: string): string {
  const fromNorm = fromFileRelPath.replace(/\\/g, '/').replace(/^\/+/, '');
  const toNorm = toAssetRelPath.replace(/\\/g, '/').replace(/^\/+/, '');

  const fromDirParts = fromNorm.split('/').filter((s) => s.length > 0 && s !== '.');
  if (fromDirParts.length > 0) {
    fromDirParts.pop();
  }
  const toParts = toNorm.split('/').filter((s) => s.length > 0 && s !== '.');

  let common = 0;
  while (
    common < fromDirParts.length &&
    common < toParts.length &&
    fromDirParts[common] === toParts[common]
  ) {
    common++;
  }

  const upCount = fromDirParts.length - common;
  const remaining = toParts.slice(common);

  if (upCount === 0) {
    if (fromDirParts.length > 0 && remaining.length === 1) {
      return `./${remaining[0]}`;
    }
    return remaining.join('/') || toNorm;
  }

  return [...Array(upCount).fill('..'), ...remaining].join('/');
}

function classifyHtmlTagAttrKind(tagName: string, attrName: string): AssetPickerKind {
  const tag = tagName.toLowerCase();
  const attr = attrName.toLowerCase();
  if (attr === 'poster') return 'image';
  if (attr === 'src' || attr === 'srcset') {
    if (tag === 'img' || tag === 'image') return 'image';
    if (tag === 'source' || tag === 'video' || tag === 'audio') return 'media';
    return 'any';
  }
  return 'any';
}

export function detectAssetCompletionContext(
  linePrefix: string,
  language: string
): AssetCompletionContext | null {
  const lang = language.toLowerCase();

  // 1. CSS url(...) context (works in CSS/SCSS and inline <style> in HTML)
  if (lang === 'css' || lang === 'scss' || lang === 'less' || lang === 'html') {
    const cssQuoted = linePrefix.match(/url\(\s*(["'])([^"'\r\n)]*)$/i);
    if (cssQuoted) {
      const quoteChar = cssQuoted[1] as '"' | "'";
      const valuePrefix = cssQuoted[2];
      return {
        kind: 'image',
        needsQuotes: false,
        quoteChar,
        valuePrefix,
        replaceStartColumnOffset: valuePrefix.length,
      };
    }
    const cssBare = linePrefix.match(/url\(\s*([^"'\s)\r\n]*)$/i);
    if (cssBare) {
      const valuePrefix = cssBare[1];
      return {
        kind: 'image',
        needsQuotes: valuePrefix.length === 0,
        quoteChar: '',
        valuePrefix,
        replaceStartColumnOffset: valuePrefix.length,
      };
    }
  }

  if (lang === 'css' || lang === 'scss' || lang === 'less') {
    return null;
  }

  // 2. HTML / JSX / TSX attribute context: <tag ... src="...", src='...', src=
  const lastOpenLt = linePrefix.lastIndexOf('<');
  const lastCloseGt = linePrefix.lastIndexOf('>');
  if (lastOpenLt === -1 || lastCloseGt > lastOpenLt) {
    return null;
  }

  const tagSlice = linePrefix.slice(lastOpenLt);
  const tagMatch = tagSlice.match(/^<([A-Za-z][A-Za-z0-9:-]*)\b/);
  if (!tagMatch) return null;
  const tagName = tagMatch[1];

  const quotedAttr = tagSlice.match(
    /\b(src|href|poster|srcset)\s*=\s*(["'])([^"'\r\n]*)$/i
  );
  if (quotedAttr) {
    const attrName = quotedAttr[1];
    const quoteChar = quotedAttr[2] as '"' | "'";
    const valuePrefix = quotedAttr[3];
    return {
      kind: classifyHtmlTagAttrKind(tagName, attrName),
      needsQuotes: false,
      quoteChar,
      valuePrefix,
      replaceStartColumnOffset: valuePrefix.length,
    };
  }

  const unquotedAttr = tagSlice.match(/\b(src|href|poster|srcset)\s*=\s*$/i);
  if (unquotedAttr) {
    const attrName = unquotedAttr[1];
    return {
      kind: classifyHtmlTagAttrKind(tagName, attrName),
      needsQuotes: true,
      quoteChar: '',
      valuePrefix: '',
      replaceStartColumnOffset: 0,
    };
  }

  return null;
}

function getFileExtension(path: string): string {
  const idx = path.lastIndexOf('.');
  if (idx === -1 || idx === path.length - 1) return '';
  return path.slice(idx + 1).toLowerCase();
}

export function collectWorkspaceAssetCandidates(
  files: ProjectFile[],
  activeFilePath: string,
  kind: AssetPickerKind
): Array<{ relativePath: string; workspacePath: string }> {
  const normActive = activeFilePath.replace(/\\/g, '/').replace(/^\/+/, '');
  const results: Array<{ relativePath: string; workspacePath: string }> = [];

  for (const file of files) {
    const normPath = file.path.replace(/\\/g, '/').replace(/^\/+/, '');
    if (!normPath || normPath === normActive) continue;
    if (normPath.startsWith('.git/') || normPath === 'ui.schema.json' || normPath === 'package.json') {
      continue;
    }
    const ext = getFileExtension(normPath);
    const isImg = IMAGE_EXTENSIONS.has(ext);
    const isMedia = MEDIA_EXTENSIONS.has(ext);

    if (kind === 'image' && !isImg) continue;
    if (kind === 'media' && !isMedia && !isImg) continue;

    results.push({
      relativePath: computeRelativeAssetPath(normActive, normPath),
      workspacePath: normPath,
    });
  }

  return results.sort((a, b) => a.relativePath.localeCompare(b.relativePath));
}
