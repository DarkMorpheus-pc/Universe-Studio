import test from 'node:test';
import assert from 'node:assert/strict';
import { INITIAL_WORKLOADS, PROJECT_TEMPLATES } from './ideData';
import {
  buildBlazeAiResponse,
  computeUnifiedDiff,
  createInitialProject,
  generateProjectFiles,
  parseCodeToDocument,
} from './codeSync';
import {
  clampPanelLayout,
  DEFAULT_PANEL_LAYOUT,
  DEFAULT_PREFERENCES,
  resolveUiFontStack,
} from './layoutMath';

test('generates idiomatic React TSX and Rust GTK4 project files with accurate line mappings', () => {
  const reactTpl = PROJECT_TEMPLATES.find((t) => t.framework === 'react-tsx')!;
  const reactProj = createInitialProject(reactTpl, 'WebPortal');
  assert.ok(reactProj.files.some((f) => f.path === 'src/App.tsx'));
  assert.ok(reactProj.files.some((f) => f.path === 'ui.schema.json'));

  const loginMapping = reactProj.lineMappings['login_button'];
  assert.ok(loginMapping, 'login_button line mapping must exist');
  assert.ok(loginMapping.declarationLine > 1);
  assert.ok(loginMapping.handlerLine && loginMapping.handlerLine > 1);

  const rustTpl = PROJECT_TEMPLATES.find((t) => t.framework === 'rust-gtk4')!;
  const rustProj = createInitialProject(rustTpl, 'BlazeGtkApp');
  const mainRs = rustProj.files.find((f) => f.path === 'src/main.rs')!;
  assert.ok(mainRs.content.includes('Button::with_label("Oturum Aç")'));
  assert.ok(rustProj.files.some((f) => f.path === 'Cargo.toml'));
});

test('non-destructive code-to-visual parser updates properties and preserves custom user code', () => {
  const tpl = PROJECT_TEMPLATES[0];
  const proj = createInitialProject(tpl, 'SyncCheck');
  const entry = proj.files.find((f) => f.isEntryUi)!;

  const modifiedCode = entry.content
    .replace('Oturum Aç', 'Hemen Bağlan')
    .replace("background: '#3B4252'", "background: '#2563EB'")
    .replace(
      '// Görsel tasarımcı senkronizasyonu bu alanı korur.',
      'const API_TIMEOUT_MS = 4500;'
    );

  const { updatedDoc, extractedCustomCode, syncedCount } = parseCodeToDocument(modifiedCode, proj.document);
  assert.ok(syncedCount >= 2);
  const btn = updatedDoc.nodes.find((n) => n.id === 'login_button')!;
  assert.equal(btn.text, 'Hemen Bağlan');
  assert.equal(btn.properties.background, '#2563EB');
  assert.ok(extractedCustomCode.includes('const API_TIMEOUT_MS = 4500;'));

  const regenerated = generateProjectFiles(proj.name, proj.packageId, tpl, updatedDoc, extractedCustomCode);
  const regenEntry = regenerated.files.find((f) => f.isEntryUi)!;
  assert.ok(regenEntry.content.includes('const API_TIMEOUT_MS = 4500;'));
});

test('BlazeAI respects permission levels 0, 2 (diff review), and 3 (auto-apply)', () => {
  const proj = createInitialProject(PROJECT_TEMPLATES[0], 'AiTest');

  const lvl0 = buildBlazeAiResponse('Login ekranındaki butonu mavi yap ve ortala.', proj, 'Qwen2.5-Local', 0);
  assert.equal(lvl0.pendingPatch, undefined);
  assert.equal(lvl0.autoAppliedDoc, undefined);

  const lvl2 = buildBlazeAiResponse('Login ekranındaki butonu mavi yap ve ortala.', proj, 'Qwen2.5-Local', 2);
  assert.ok(lvl2.pendingPatch, 'Level 2 must produce a pending diff patch awaiting user approval');
  assert.ok(lvl2.pendingPatch.diffLines.some((d) => d.type === 'add'));
  assert.ok(lvl2.pendingPatch.proposedDocument, 'Level 2 must include proposedDocument');
  const proposedBtn = lvl2.pendingPatch.proposedDocument.nodes.find((n) => n.id === 'login_button')!;
  assert.equal(proposedBtn.properties.background, '#2563EB');

  const lvl3 = buildBlazeAiResponse('Login ekranındaki butonu mavi yap ve ortala.', proj, 'Qwen2.5-Local', 3);
  assert.ok(lvl3.autoAppliedDoc, 'Level 3 must return autoAppliedDoc with Git checkpoint notice');
});

test('computeUnifiedDiff highlights added and removed lines cleanly', () => {
  const diff = computeUnifiedDiff('line 1\ncolor: red;\nline 3', 'line 1\ncolor: blue;\nline 3');
  assert.ok(diff.some((d) => d.type === 'remove' && d.content === 'color: red;'));
  assert.ok(diff.some((d) => d.type === 'add' && d.content === 'color: blue;'));
});

test('defaults UI typography to Google Sans Flex and clamps panel layout boundaries safely', () => {
  assert.equal(DEFAULT_PREFERENCES.uiFont, 'Google Sans Flex');
  assert.ok(resolveUiFontStack(DEFAULT_PREFERENCES.uiFont).includes('Google Sans Flex'));

  const clamped = clampPanelLayout(
    { explorerWidth: 40, leftWorkspacePercent: 95, bottomPanelHeight: 900 },
    DEFAULT_PANEL_LAYOUT
  );
  assert.equal(clamped.explorerWidth, 140);
  assert.equal(clamped.leftWorkspacePercent, 76);
  assert.equal(clamped.bottomPanelHeight, 480);

  const nonFinite = clampPanelLayout(
    { explorerWidth: Number.NaN, leftWorkspacePercent: Number.POSITIVE_INFINITY },
    DEFAULT_PANEL_LAYOUT
  );
  assert.equal(nonFinite.explorerWidth, DEFAULT_PANEL_LAYOUT.explorerWidth);
  assert.equal(nonFinite.leftWorkspacePercent, DEFAULT_PANEL_LAYOUT.leftWorkspacePercent);

  const depIds = INITIAL_WORKLOADS.flatMap((w) => w.dependencies.map((d) => d.id));
  assert.equal(new Set(depIds).size, depIds.length, 'Every workload dependency ID must be unique');

  const eguiTpl = PROJECT_TEMPLATES.find((t) => t.framework === 'rust-egui')!;
  const eguiWl = INITIAL_WORKLOADS.find((w) => w.id === eguiTpl.workloadId)!;
  assert.equal(eguiWl.dependencies.filter((d) => d.required && !d.installed).length, 0);

  const flutterTpl = PROJECT_TEMPLATES.find((t) => t.framework === 'flutter-dart')!;
  const flutterWl = INITIAL_WORKLOADS.find((w) => w.id === flutterTpl.workloadId)!;
  const flutterMissing = flutterWl.dependencies.filter((d) => d.required && !d.installed);
  assert.equal(flutterMissing.length, 1);
  assert.equal(flutterMissing[0].id, 'dep-flutter-sdk');
});

