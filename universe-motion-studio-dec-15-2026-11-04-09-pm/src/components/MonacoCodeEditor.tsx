import React, { useEffect, useRef } from 'react';
import Editor, { loader, OnMount } from '@monaco-editor/react';
import * as monaco from 'monaco-editor';
import type { LspDiagnostic, PickedAssetResult } from '../engine/tauriBridge';
import { isTauriRuntime, studioApi } from '../engine/tauriBridge';
import {
  collectWorkspaceAssetCandidates,
  detectAssetCompletionContext,
  type AssetPickerKind,
} from '../engine/livePreviewHelpers';
import type { ProjectFile } from '../types/ide';
import { lspClient } from '../engine/lspClient';
import editorWorker from 'monaco-editor/editor/editor.worker?worker';
import jsonWorker from 'monaco-editor/language/json/json.worker?worker';
import cssWorker from 'monaco-editor/language/css/css.worker?worker';
import htmlWorker from 'monaco-editor/language/html/html.worker?worker';
import tsWorker from 'monaco-editor/language/typescript/ts.worker?worker';

// Configure Monaco for 100% offline local bundling inside Tauri 2 & Vite
if (typeof self !== 'undefined') {
  (self as unknown as { MonacoEnvironment?: unknown }).MonacoEnvironment = {
    getWorker(_: string, label: string) {
      if (label === 'json') return new jsonWorker();
      if (label === 'css' || label === 'scss' || label === 'less') return new cssWorker();
      if (label === 'html' || label === 'handlebars' || label === 'razor') return new htmlWorker();
      if (label === 'typescript' || label === 'javascript') return new tsWorker();
      return new editorWorker();
    },
  };
}

loader.config({ monaco });

interface MonacoCodeEditorProps {
  filePath: string;
  language: string;
  value: string;
  fontSize: number;
  fontFamily: string;
  highlightedLine: number | null;
  diagnostics?: LspDiagnostic[];
  workspaceRoot?: string;
  workspaceFiles?: ProjectFile[];
  readOnly?: boolean;
  wordWrap?: boolean;
  showMinimap?: boolean;
  onChange: (value: string) => void;
  onSaveShortcut: (latestValue: string) => void;
  onCursorChange?: (line: number, column: number) => void;
  onNavigateToLocation?: (relativePath: string, line: number, column: number) => void;
  onAssetImported?: (result: PickedAssetResult) => void;
  onEditorMessage?: (level: 'info' | 'warn' | 'error', message: string) => void;
}

export function resolveMonacoLanguage(filePath: string, fallbackLang?: string): string {
  const lower = filePath.toLowerCase();
  if (lower.endsWith('.tsx') || lower.endsWith('.ts')) return 'typescript';
  if (lower.endsWith('.jsx') || lower.endsWith('.js')) return 'javascript';
  if (lower.endsWith('.json')) return 'json';
  if (lower.endsWith('.css') || lower.endsWith('.scss')) return 'css';
  if (lower.endsWith('.html') || lower.endsWith('.htm') || lower.endsWith('.vue')) return 'html';
  if (lower.endsWith('.xml') || lower.endsWith('.csproj') || lower.endsWith('.xaml')) return 'xml';
  if (lower.endsWith('.rs')) return 'rust';
  if (lower.endsWith('.cs')) return 'csharp';
  if (lower.endsWith('.kt') || lower.endsWith('.kts')) return 'kotlin';
  if (lower.endsWith('.dart')) return 'dart';
  if (lower.endsWith('.cpp') || lower.endsWith('.hpp') || lower.endsWith('.h')) return 'cpp';
  if (lower.endsWith('.toml') || lower.endsWith('.ini')) return 'ini';
  if (lower.endsWith('.md')) return 'markdown';
  return fallbackLang || 'plaintext';
}

export const MonacoCodeEditor: React.FC<MonacoCodeEditorProps> = ({
  filePath,
  language,
  value,
  fontSize,
  fontFamily,
  highlightedLine,
  diagnostics,
  workspaceRoot,
  workspaceFiles,
  readOnly = false,
  wordWrap = false,
  showMinimap = false,
  onChange,
  onSaveShortcut,
  onCursorChange,
  onNavigateToLocation,
  onAssetImported,
  onEditorMessage,
}) => {
  const editorRef = useRef<monaco.editor.IStandaloneCodeEditor | null>(null);
  const decorationsRef = useRef<monaco.editor.IEditorDecorationsCollection | null>(null);
  const onSaveRef = useRef(onSaveShortcut);
  onSaveRef.current = onSaveShortcut;
  const onCursorRef = useRef(onCursorChange);
  onCursorRef.current = onCursorChange;
  const workspaceRootRef = useRef(workspaceRoot);
  workspaceRootRef.current = workspaceRoot;
  const filePathRef = useRef(filePath);
  filePathRef.current = filePath;
  const workspaceFilesRef = useRef<ProjectFile[]>(workspaceFiles ?? []);
  workspaceFilesRef.current = workspaceFiles ?? [];
  const onAssetImportedRef = useRef(onAssetImported);
  onAssetImportedRef.current = onAssetImported;
  const onEditorMessageRef = useRef(onEditorMessage);
  onEditorMessageRef.current = onEditorMessage;

  const applyHighlightLine = (
    editor: monaco.editor.IStandaloneCodeEditor,
    line: number | null
  ) => {
    if (line && line > 0) {
      editor.revealLineInCenter(line);
      editor.setPosition({ lineNumber: line, column: 1 });
      decorationsRef.current?.clear();
      decorationsRef.current = editor.createDecorationsCollection([
        {
          range: new monaco.Range(line, 1, line, 1),
          options: {
            isWholeLine: true,
            className: 'bg-[#263547]/55',
            linesDecorationsClassName: 'border-l-2 border-[#4D78A8]',
          },
        },
      ]);
    } else {
      decorationsRef.current?.clear();
    }
  };

  const handleMount: OnMount = (editor, monacoInstance) => {
    editorRef.current = editor;

    const tsLang = monaco.typescript;
    if (tsLang?.typescriptDefaults) {
      tsLang.typescriptDefaults.setCompilerOptions({
        ...tsLang.typescriptDefaults.getCompilerOptions(),
        jsx: tsLang.JsxEmit.ReactJSX,
        target: tsLang.ScriptTarget.ESNext,
        allowNonTsExtensions: true,
      });
      tsLang.typescriptDefaults.setDiagnosticsOptions({
        noSemanticValidation: true,
      });
    }
    if (tsLang?.javascriptDefaults) {
      tsLang.javascriptDefaults.setCompilerOptions({
        ...tsLang.javascriptDefaults.getCompilerOptions(),
        jsx: tsLang.JsxEmit.ReactJSX,
        target: tsLang.ScriptTarget.ESNext,
        allowNonTsExtensions: true,
        allowJs: true,
      });
      tsLang.javascriptDefaults.setDiagnosticsOptions({
        noSemanticValidation: true,
      });
    }

    monacoInstance.editor.defineTheme('universe-charcoal', {
      base: 'vs-dark',
      inherit: true,
      rules: [],
      colors: {
        'editor.background': '#181818',
        'editor.lineHighlightBackground': '#202226',
        'editorLineNumber.foreground': '#5C6068',
        'editorLineNumber.activeForeground': '#D4D6DC',
        'editorGutter.background': '#181818',
        'editor.selectionBackground': '#264F78',
      },
    });
    monacoInstance.editor.setTheme('universe-charcoal');

    editor.addCommand(monacoInstance.KeyMod.CtrlCmd | monacoInstance.KeyCode.KeyS, () => {
      onSaveRef.current(editor.getValue());
    });

    editor.onDidChangeCursorPosition((ev) => {
      onCursorRef.current?.(ev.position.lineNumber, ev.position.column);
    });

    applyHighlightLine(editor, highlightedLine);
  };

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor) return;
    applyHighlightLine(editor, highlightedLine);
  }, [highlightedLine, filePath]);

  useEffect(() => {
    const editor = editorRef.current;
    if (!editor) return;
    const model = editor.getModel();
    if (!model) return;
    const markers: monaco.editor.IMarkerData[] = (diagnostics ?? []).map((d) => ({
      startLineNumber: Math.max(1, d.line),
      startColumn: Math.max(1, d.character),
      endLineNumber: Math.max(1, d.line),
      endColumn: Math.max(2, d.character + 1),
      message: d.message,
      severity:
        d.severity === 'error'
          ? monaco.MarkerSeverity.Error
          : d.severity === 'warning'
            ? monaco.MarkerSeverity.Warning
            : d.severity === 'hint'
              ? monaco.MarkerSeverity.Hint
              : monaco.MarkerSeverity.Info,
      source: 'LSP',
    }));
    monaco.editor.setModelMarkers(model, 'universe-lsp', markers);
    return () => {
      monaco.editor.setModelMarkers(model, 'universe-lsp', []);
    };
  }, [diagnostics, filePath]);

  // Register real LSP providers (completion, hover, definition) scoped to the active workspace, model & language family
  useEffect(() => {
    const monacoLang = resolveMonacoLanguage(filePath, language);
    const lspFamily =
      monacoLang === 'rust'
        ? 'rust'
        : monacoLang === 'typescript' || monacoLang === 'javascript'
          ? 'typescript'
          : null;
    if (!workspaceRoot || !lspFamily) return;

    const matchModel = (model: monaco.editor.ITextModel): boolean => {
      const p = model.uri.path.replace(/^\/+/, '');
      return p === filePath || p.endsWith(`/${filePath}`);
    };

    const compDisp = monaco.languages.registerCompletionItemProvider(monacoLang, {
      triggerCharacters: ['.', ':', '>'],
      async provideCompletionItems(model, position) {
        if (!matchModel(model)) return { suggestions: [] };
        const modelVer = model.getVersionId();
        const items = await lspClient.requestCompletion(
          workspaceRoot,
          filePath,
          position.lineNumber - 1,
          position.column - 1,
          lspFamily
        );
        if (model.isDisposed() || model.getVersionId() !== modelVer) {
          return { suggestions: [] };
        }
        const word = model.getWordUntilPosition(position);
        const range = new monaco.Range(
          position.lineNumber,
          word.startColumn,
          position.lineNumber,
          word.endColumn
        );
        return {
          suggestions: items.map((item) => ({
            label: item.label,
            kind: (item.kind as monaco.languages.CompletionItemKind) || monaco.languages.CompletionItemKind.Text,
            detail: item.detail ?? undefined,
            documentation: item.documentation ?? undefined,
            insertText: item.insertText ?? item.label,
            range,
          })),
        };
      },
    });

    const hoverDisp = monaco.languages.registerHoverProvider(monacoLang, {
      async provideHover(model, position) {
        if (!matchModel(model)) return null;
        const modelVer = model.getVersionId();
        const res = await lspClient.requestHover(
          workspaceRoot,
          filePath,
          position.lineNumber - 1,
          position.column - 1,
          lspFamily
        );
        if (!res || model.isDisposed() || model.getVersionId() !== modelVer) return null;
        return {
          contents: [{ value: res.contents }],
          range: res.range
            ? new monaco.Range(
                res.range.startLine + 1,
                res.range.startCharacter + 1,
                res.range.endLine + 1,
                res.range.endCharacter + 1
              )
            : undefined,
        };
      },
    });

    const defDisp = monaco.languages.registerDefinitionProvider(monacoLang, {
      async provideDefinition(model, position) {
        if (!matchModel(model)) return null;
        const modelVer = model.getVersionId();
        const locs = await lspClient.requestDefinition(
          workspaceRoot,
          filePath,
          position.lineNumber - 1,
          position.column - 1,
          lspFamily
        );
        if (model.isDisposed() || model.getVersionId() !== modelVer) return null;
        const firstInside = locs.find((l) => l.insideWorkspace && l.relativePath);
        if (!firstInside || !firstInside.relativePath) return null;
        if (firstInside.relativePath !== filePath && onNavigateToLocation) {
          onNavigateToLocation(
            firstInside.relativePath,
            firstInside.range.startLine + 1,
            firstInside.range.startCharacter + 1
          );
          return null;
        }
        return {
          uri: model.uri,
          range: new monaco.Range(
            firstInside.range.startLine + 1,
            firstInside.range.startCharacter + 1,
            firstInside.range.endLine + 1,
            firstInside.range.endCharacter + 1
          ),
        };
      },
    });

    return () => {
      compDisp.dispose();
      hoverDisp.dispose();
      defDisp.dispose();
    };
  }, [workspaceRoot, filePath, language, onNavigateToLocation]);

  // Register "Dosyalarda seç..." native asset picker command and src/href/url completion provider
  useEffect(() => {
    const monacoLang = resolveMonacoLanguage(filePath, language);
    if (
      monacoLang !== 'html' &&
      monacoLang !== 'javascript' &&
      monacoLang !== 'typescript' &&
      monacoLang !== 'css' &&
      monacoLang !== 'scss'
    ) {
      return;
    }

    const matchModel = (model: monaco.editor.ITextModel): boolean => {
      const p = model.uri.path.replace(/^\/+/, '');
      return p === filePath || p.endsWith(`/${filePath}`);
    };

    const cmdId = `universe.pickAssetFile.${monacoLang}`;
    const cmdDisp = monaco.editor.registerCommand(
      cmdId,
      async (
        _accessor,
        payload?: {
          lineNumber: number;
          replaceStartColumn: number;
          replaceEndColumn: number;
          needsQuotes: boolean;
          assetKind: AssetPickerKind;
        }
      ) => {
        const editor = editorRef.current;
        const root = workspaceRootRef.current;
        const currentFilePath = filePathRef.current;
        if (!editor || !root || !isTauriRuntime() || !payload) return;
        const modelBefore = editor.getModel();
        if (!modelBefore || modelBefore.isDisposed()) return;
        const expectedVersionId = modelBefore.getVersionId();

        try {
          const picked = await studioApi.studioPickAndImportAsset(
            root,
            currentFilePath,
            payload.assetKind
          );
          if (!picked) {
            return;
          }
          const model = editor.getModel();
          if (
            !model ||
            model.isDisposed() ||
            filePathRef.current !== currentFilePath ||
            model.getVersionId() !== expectedVersionId
          ) {
            onEditorMessageRef.current?.(
              'info',
              `Varlık hazır (${picked.relativePath}), ancak editör değiştiği için otomatik ekleme atlandı.`
            );
            onAssetImportedRef.current?.(picked);
            return;
          }
          const insertedText = payload.needsQuotes
            ? `"${picked.relativePath}"`
            : picked.relativePath;
          const replaceRange = new monaco.Range(
            payload.lineNumber,
            payload.replaceStartColumn,
            payload.lineNumber,
            payload.replaceEndColumn
          );
          editor.executeEdits('universe-asset-picker', [
            {
              range: replaceRange,
              text: insertedText,
              forceMoveMarkers: true,
            },
          ]);
          const endCol = payload.replaceStartColumn + insertedText.length;
          editor.setPosition({ lineNumber: payload.lineNumber, column: endCol });
          editor.focus();
          onAssetImportedRef.current?.(picked);
        } catch (err) {
          const msg = err instanceof Error ? err.message : String(err);
          onEditorMessageRef.current?.('error', `Görsel seçme hatası: ${msg}`);
        }
      }
    );

    const assetCompDisp = monaco.languages.registerCompletionItemProvider(monacoLang, {
      triggerCharacters: ['=', '"', "'", '/', '(', '.'],
      provideCompletionItems(model, position) {
        if (!matchModel(model)) return { suggestions: [] };
        const lineContent = model.getLineContent(position.lineNumber);
        const currentLinePrefix = lineContent.slice(0, position.column - 1);
        // Support multi-line HTML/JSX tags (e.g., `<img\n  class="..."\n  src="`) by including up to 8 preceding lines when needed
        let contextPrefix = currentLinePrefix;
        if (monacoLang !== 'css' && monacoLang !== 'scss' && !currentLinePrefix.includes('<')) {
          const startLine = Math.max(1, position.lineNumber - 8);
          const prevLines: string[] = [];
          for (let ln = startLine; ln < position.lineNumber; ln++) {
            prevLines.push(model.getLineContent(ln));
          }
          prevLines.push(currentLinePrefix);
          contextPrefix = prevLines.join('\n');
        }
        const ctx = detectAssetCompletionContext(contextPrefix, monacoLang);
        if (!ctx) return { suggestions: [] };

        const replaceStartColumn = Math.max(1, position.column - ctx.replaceStartColumnOffset);
        const replaceRange = new monaco.Range(
          position.lineNumber,
          replaceStartColumn,
          position.lineNumber,
          position.column
        );
        const zeroRange = new monaco.Range(
          position.lineNumber,
          position.column,
          position.lineNumber,
          position.column
        );

        const suggestions: monaco.languages.CompletionItem[] = [];

        if (workspaceRootRef.current && isTauriRuntime()) {
          suggestions.push({
            label: 'Dosyalarda seç...',
            kind: monaco.languages.CompletionItemKind.Folder,
            detail: 'Klasörlerden görsel/dosya seç ve yolu otomatik tamamla',
            documentation:
              'Yerel dosya seçiciyi açar; proje dışından seçilen dosyayı projeye kopyalayıp göreli yolu koda ekler.',
            sortText: '0000',
            filterText: `${ctx.valuePrefix} Dosyalarda seç`,
            insertText: '',
            range: zeroRange,
            command: {
              id: cmdId,
              title: 'Dosyalarda seç...',
              arguments: [
                {
                  lineNumber: position.lineNumber,
                  replaceStartColumn,
                  replaceEndColumn: position.column,
                  needsQuotes: ctx.needsQuotes,
                  assetKind: ctx.kind,
                },
              ],
            },
          });
        }

        const candidates = collectWorkspaceAssetCandidates(
          workspaceFilesRef.current,
          filePathRef.current,
          ctx.kind
        );
        candidates.forEach((cand, idx) => {
          const textToInsert = ctx.needsQuotes ? `"${cand.relativePath}"` : cand.relativePath;
          suggestions.push({
            label: cand.relativePath,
            kind: monaco.languages.CompletionItemKind.File,
            detail: cand.workspacePath,
            sortText: `0001_${String(idx).padStart(4, '0')}`,
            insertText: textToInsert,
            range: replaceRange,
          });
        });

        return { suggestions };
      },
    });

    return () => {
      assetCompDisp.dispose();
      cmdDisp.dispose();
    };
  }, [filePath, language]);

  useEffect(() => {
    const onCmd = (ev: Event) => {
      const detail = (ev as CustomEvent<{ action: string; line?: number }>).detail;
      const editor = editorRef.current;
      if (!detail || !editor) return;
      const model = editor.getModel();
      editor.focus();

      switch (detail.action) {
        case 'undo':
          editor.trigger('menu', 'undo', null);
          break;
        case 'redo':
          editor.trigger('menu', 'redo', null);
          break;
        case 'selectAll':
          if (model) {
            editor.setSelection(model.getFullModelRange());
          }
          break;
        case 'cut': {
          const sel = editor.getSelection();
          if (model && sel && !sel.isEmpty()) {
            const text = model.getValueInRange(sel);
            void navigator.clipboard?.writeText(text).catch(() => {});
            editor.executeEdits('menu-cut', [{ range: sel, text: '' }]);
          }
          break;
        }
        case 'copy': {
          const sel = editor.getSelection();
          if (model && sel && !sel.isEmpty()) {
            const text = model.getValueInRange(sel);
            void navigator.clipboard?.writeText(text).catch(() => {});
          }
          break;
        }
        case 'paste': {
          void navigator.clipboard
            ?.readText()
            .then((clip) => {
              const sel = editor.getSelection();
              if (sel && clip) {
                editor.executeEdits('menu-paste', [{ range: sel, text: clip }]);
              }
            })
            .catch(() => {});
          break;
        }
        case 'gotoLineNum':
          if (detail.line && detail.line > 0) {
            editor.revealLineInCenter(detail.line);
            editor.setPosition({ lineNumber: detail.line, column: 1 });
          }
          break;
        case 'runSelectedInTerminal': {
          if (!model) break;
          const sel = editor.getSelection();
          let snippet = sel && !sel.isEmpty() ? model.getValueInRange(sel) : '';
          if (!snippet.trim()) {
            const pos = editor.getPosition();
            if (pos) snippet = model.getLineContent(pos.lineNumber);
          }
          if (snippet.trim()) {
            window.dispatchEvent(
              new CustomEvent('blaze:terminal-command', {
                detail: { type: 'run-text', text: snippet.trim() },
              })
            );
          }
          break;
        }
        default: {
          const act = editor.getAction(detail.action);
          if (act) {
            void act.run();
          } else {
            editor.trigger('menu', detail.action, null);
          }
          break;
        }
      }
    };
    window.addEventListener('blaze:editor-command', onCmd);
    return () => window.removeEventListener('blaze:editor-command', onCmd);
  }, []);

  const monacoLang = resolveMonacoLanguage(filePath, language);

  return (
    <div className="w-full h-full min-h-0 overflow-hidden bg-[#181818]">
      <Editor
        path={filePath}
        language={monacoLang}
        value={value}
        theme="universe-charcoal"
        onMount={handleMount}
        onChange={(nextVal) => onChange(nextVal ?? '')}
        loading={
          <div className="h-full w-full flex items-center justify-center text-xs font-mono text-[#7E828C] bg-[#181818]">
            Monaco Editör yükleniyor...
          </div>
        }
        options={{
          readOnly,
          fontSize,
          fontFamily,
          fontLigatures: true,
          minimap: { enabled: showMinimap },
          scrollBeyondLastLine: false,
          automaticLayout: true,
          tabSize: 2,
          wordWrap: wordWrap ? 'on' : 'off',
          lineNumbersMinChars: 4,
          renderLineHighlight: 'line',
          bracketPairColorization: { enabled: true },
          padding: { top: 8, bottom: 8 },
          smoothScrolling: true,
          quickSuggestions: { other: true, comments: false, strings: true },
        }}
      />
    </div>
  );
};
