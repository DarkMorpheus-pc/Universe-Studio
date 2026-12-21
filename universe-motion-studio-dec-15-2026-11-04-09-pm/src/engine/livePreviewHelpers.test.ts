import test from 'node:test';
import assert from 'node:assert/strict';
import type { ProjectFile } from '../types/ide';
import {
  collectWorkspaceAssetCandidates,
  computeRelativeAssetPath,
  detectAssetCompletionContext,
  isFreeformHtmlDocument,
  isHtmlFilePath,
  shouldRunSchemaSyncOnSave,
} from './livePreviewHelpers';

test('detectAssetCompletionContext matches HTML, JSX, and CSS asset attributes', () => {
  const unquotedImg = detectAssetCompletionContext('    <img src=', 'html');
  assert.ok(unquotedImg);
  assert.equal(unquotedImg.kind, 'image');
  assert.equal(unquotedImg.needsQuotes, true);
  assert.equal(unquotedImg.valuePrefix, '');

  const quotedImg = detectAssetCompletionContext('    <img src="../assets/', 'html');
  assert.ok(quotedImg);
  assert.equal(quotedImg.kind, 'image');
  assert.equal(quotedImg.needsQuotes, false);
  assert.equal(quotedImg.quoteChar, '"');
  assert.equal(quotedImg.valuePrefix, '../assets/');

  const singleQuotedImg = detectAssetCompletionContext("<img src='img/", 'typescript');
  assert.ok(singleQuotedImg);
  assert.equal(singleQuotedImg.kind, 'image');
  assert.equal(singleQuotedImg.quoteChar, "'");
  assert.equal(singleQuotedImg.valuePrefix, 'img/');

  const videoPoster = detectAssetCompletionContext('<video poster="', 'html');
  assert.ok(videoPoster);
  assert.equal(videoPoster.kind, 'image');

  const sourceSrc = detectAssetCompletionContext('<source src="', 'html');
  assert.ok(sourceSrc);
  assert.equal(sourceSrc.kind, 'media');

  const linkHref = detectAssetCompletionContext('<link rel="stylesheet" href="', 'html');
  assert.ok(linkHref);
  assert.equal(linkHref.kind, 'any');

  const scriptSrc = detectAssetCompletionContext('<script src="', 'html');
  assert.ok(scriptSrc);
  assert.equal(scriptSrc.kind, 'any');

  const cssBare = detectAssetCompletionContext('  background-image: url(', 'css');
  assert.ok(cssBare);
  assert.equal(cssBare.kind, 'image');
  assert.equal(cssBare.needsQuotes, true);

  const cssQuoted = detectAssetCompletionContext('  background: url("./img', 'css');
  assert.ok(cssQuoted);
  assert.equal(cssQuoted.kind, 'image');
  assert.equal(cssQuoted.needsQuotes, false);
  assert.equal(cssQuoted.valuePrefix, './img');

  assert.equal(detectAssetCompletionContext('<div class="btn', 'html'), null);
  assert.equal(detectAssetCompletionContext('const x = "foo', 'typescript'), null);

  // Multi-line HTML tag where `<img` started on a previous line
  const multilineImg = detectAssetCompletionContext('<img\n  class="rounded"\n  src="', 'html');
  assert.ok(multilineImg);
  assert.equal(multilineImg.kind, 'image');
  assert.equal(multilineImg.needsQuotes, false);
  assert.equal(multilineImg.quoteChar, '"');
});

test('computeRelativeAssetPath computes clean POSIX relative paths', () => {
  assert.equal(
    computeRelativeAssetPath('src/index.html', 'assets/images/logo.png'),
    '../assets/images/logo.png'
  );
  assert.equal(computeRelativeAssetPath('index.html', 'assets/a.png'), 'assets/a.png');
  assert.equal(
    computeRelativeAssetPath('src/pages/home.html', 'src/img/bg.jpg'),
    '../img/bg.jpg'
  );
  assert.equal(computeRelativeAssetPath('src/index.html', 'src/hero.webp'), './hero.webp');
});

test('isFreeformHtmlDocument and shouldRunSchemaSyncOnSave protect pasted HTML from overwrite', () => {
  const bootstrapHtml = `<!DOCTYPE html>
<html lang="tr">
<head>
  <link rel="stylesheet" href="https://cdn.jsdelivr.net/npm/bootstrap@4.6.2/dist/css/bootstrap.min.css">
</head>
<body class="p-4">
  <div class="container bg-warning p-3">
    <button class="btn btn-primary">Kaydet</button>
  </div>
</body>
</html>`;

  assert.equal(isHtmlFilePath('src/index.html'), true);
  assert.equal(isHtmlFilePath('src/App.tsx'), false);
  assert.equal(isFreeformHtmlDocument('src/index.html', bootstrapHtml, 3), true);
  assert.equal(shouldRunSchemaSyncOnSave(bootstrapHtml), false);

  const schemaHtml = `<!DOCTYPE html>
<html><body>
  <!-- @node id="btn_1" type="Button" x=20 y=20 w=120 h=36 bg="#2563EB" radius=8 -->
  <button id="btn_1">Kaydet</button>
</body></html>`;
  assert.equal(isFreeformHtmlDocument('src/index.html', schemaHtml, 1), false);
  assert.equal(shouldRunSchemaSyncOnSave(schemaHtml), true);
  assert.equal(isFreeformHtmlDocument('src/index.html', schemaHtml, 0), true);
});

test('collectWorkspaceAssetCandidates filters by kind and computes relative paths', () => {
  const files: ProjectFile[] = [
    { path: 'src/index.html', name: 'index.html', language: 'html', content: '' },
    { path: 'assets/images/hero.png', name: 'hero.png', language: 'plaintext', content: '' },
    { path: 'assets/media/intro.mp4', name: 'intro.mp4', language: 'plaintext', content: '' },
    { path: 'styles/solar-theme.css', name: 'solar-theme.css', language: 'css', content: '' },
  ];

  const imgs = collectWorkspaceAssetCandidates(files, 'src/index.html', 'image');
  assert.deepEqual(imgs, [
    { relativePath: '../assets/images/hero.png', workspacePath: 'assets/images/hero.png' },
  ]);

  const media = collectWorkspaceAssetCandidates(files, 'src/index.html', 'media');
  assert.equal(media.length, 2);
  assert.ok(media.some((m) => m.relativePath === '../assets/media/intro.mp4'));
  assert.ok(media.some((m) => m.relativePath === '../assets/images/hero.png'));

  const anyAssets = collectWorkspaceAssetCandidates(files, 'src/index.html', 'any');
  assert.ok(anyAssets.some((a) => a.relativePath === '../styles/solar-theme.css'));
  assert.ok(!anyAssets.some((a) => a.workspacePath === 'src/index.html'));
});
