# Universe Motion Studio: Canli Tarayici On Izleme ve Gorsel Dosya Secici Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Upgrade Universe Motion Studio's web preview into a full-pane, real-browser loopback preview (with live buffer overlay, Bootstrap/CDN support, safe local image rendering, device presets, inspect-element jump-to-line, and console drawer) and add a Monaco `"Dosyalarda seç..."` native asset picker for `src=`/`href=`/`url(`.

**Architecture:** Extend the existing Tokio-based `LocalWebPreviewServer` (`src-tauri/src/web_preview.rs`) with an in-memory unsaved buffer overlay, opaque handle map for host images, `data-blaze-line` tagging, and an inspector/console postMessage bridge, while keeping the main Tauri window CSP strictly locked (only allowing `http://127.0.0.1:*` in `frame-src`). Add a native asset import IPC (`studio_pick_and_import_asset`) backed by `tauri-plugin-dialog`, pure frontend helpers for freeform HTML classification and asset-completion context detection, Monaco autocomplete command wiring, `App.tsx` freeform save protection, and a full-pane `RightDesignerPane.tsx` live browser view that hides the WinForms Toolbox/Properties dock in Live Web mode.

**Tech Stack:** Rust (`src-tauri`, `tokio`, `tauri-plugin-dialog`, `uuid`, `libc`), Tauri 2, React 19, TypeScript, Monaco Editor (`monaco-editor`), `lucide-react`, `node:test` + `tsx`.

**Spec:** `/home/darkmorpheus/UniverseStudio/docs/superpowers/specs/2026-12-21-live-preview-and-asset-picker-design.md`

## Global Constraints

- Zero new external Rust crates in `Cargo.toml` / `src-tauri/Cargo.toml` (only add existing workspace member `uuid.workspace = true` to `src-tauri/Cargo.toml`).
- Strict IDE CSP preservation in `src-tauri/tauri.conf.json`: ONLY append `http://127.0.0.1:*` to `frame-src`; keep `script-src` SHA-256 hash (`'sha256-utNTgMug1USbbk0KFPtrn96tyroo7nsxgt3vJP+QoWY='`), `style-src`, `img-src`, and `default-src` untouched.
- Never expose an arbitrary `?path=` endpoint on `LocalWebPreviewServer`; external host images may ONLY be served via opaque per-path handles (`/__blaze_ext_img/<opaque-id>`) registered from editor HTML/CSS plus `Referrer-Policy: no-referrer`, `Content-Security-Policy: sandbox`, `X-Content-Type-Options: nosniff`, `O_NOFOLLOW`, and 25 MB limit.
- Zero emojis and zero hardcoded `/home/<user>` developer paths anywhere in source code, UI copy, or tests.
- All changes live inside `/home/darkmorpheus/UniverseStudio` (working directory for all git/cargo/npm commands below).

## Review Focus

1. **`<script>`/`<style>` bodies containing `<` comparisons (e.g. `if (a < b && c > d)`) corrupted by HTML line tagging:** `transform_preview_html` must skip raw `<script>`, `<style>`, `<!-- -->`, and `<!DOCTYPE>` blocks completely (pinned in Task 1).
2. **UTF-8 Turkish characters and spaces in pasted local image paths (`Yapıştırılan resim.png`):** Both `transform_preview_html` opaque-handle rewriting and `sanitize_asset_filename` must handle spaces and Turkish letters cleanly without broken URLs or collisions (pinned in Task 1 and Task 2).
3. **Spoofed/unauthorized access to `/__blaze_ext_img/<id>` or `postMessage` events:** Unknown opaque handles, symlinks, non-image extensions, and blocked dot-dirs (`.ssh`, `.gnupg`, `.config`, `.blaze-signing`, `blazeai_secrets.json`) must be rejected with `403`/`404`, and frontend `postMessage` listeners must verify `origin`, `source`, and `previewToken` (pinned in Task 1 and Task 6).
4. **Data loss when pressing `Ctrl+S` on freeform HTML inside a project that previously had `ui.schema.json` nodes:** `handleCodeChangeAndSync` must preserve raw HTML verbatim whenever `newContent` lacks `@node` markers, while `@node`-annotated projects retain full schema sync and `onTriggerLiveEvent` (pinned in Task 3 and Task 5).
5. **Canceling the native file picker or triggering `"Dosyalarda seç..."` without quotes (`<img src=`):** Cancellation (`Ok(None)`) must leave the editor buffer untouched; `src=` without quotes must insert `"<relativePath>"` cleanly without double quotes (pinned in Task 3 and Task 4).

---

## File Structure

- Modify: `src-tauri/Cargo.toml` — Add `uuid.workspace = true`.
- Modify: `src-tauri/tauri.conf.json` — Allow `http://127.0.0.1:*` in `frame-src` only.
- Modify: `src-tauri/src/web_preview.rs` — Session token, in-memory `overlay_files`, opaque `ext_img_handles`, extended MIME map, HTML line tagging + workspace-first image rewrite + bridge script, CSS `url(...)` rewrite, `/__blaze_ext_img/<id>` handler, unit tests.
- Modify: `src-tauri/src/ipc.rs` & `src-tauri/src/lib.rs` — `PickedAssetResult`, `import_or_resolve_picked_asset`, `sanitize_asset_filename`, `studio_pick_and_import_asset`, `studio_sync_preview_buffers`, unit tests.
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/tauriBridge.ts` — Add `previewToken` to `WebPreviewLaunchResult`, `PickedAssetResult`, `studioSyncPreviewBuffers`, `studioPickAndImportAsset`.
- Create: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/livePreviewHelpers.ts` — Pure helpers for freeform HTML classification, save preservation, relative POSIX path math, `detectAssetCompletionContext`, workspace asset candidate listing.
- Create: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/livePreviewHelpers.test.ts` — Unit tests for all pure helpers.
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/components/MonacoCodeEditor.tsx` & `src/components/LeftCodePane.tsx` — Register `universe.pickAssetFile` command and asset completion provider (`"Dosyalarda seç..."` + workspace assets); expose live unsaved drafts upward.
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/App.tsx` — Freeform HTML `Ctrl+S` save guard, debounced `studioSyncPreviewBuffers`, auto-switch to `live` on freeform HTML, source-line jump wiring.
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/components/RightDesignerPane.tsx` — Full-pane Live Web Preview (hiding Toolbox+Properties dock), device viewport selector, inspect-element toggle, refresh & external browser controls, collapsible Preview Console drawer, freeform `Tasarım` banner, `srcDoc` non-disk fallback.

---

### Task 1: Upgrade `LocalWebPreviewServer` and Update `tauri.conf.json` CSP

**Files:**
- Modify: `src-tauri/Cargo.toml:19-36`
- Modify: `src-tauri/tauri.conf.json:24-26`
- Modify: `src-tauri/src/web_preview.rs:1-387`

**Interfaces:**
- Consumes: `universe_fs::resolve_workspace_path`, `uuid::Uuid`, `tokio::net::TcpListener`
- Produces:
  - `WebPreviewLaunchResult { pub url: String, pub port: u16, pub opened_in_browser: bool, pub browser_message: String, pub preview_token: String }` (serialized `camelCase`)
  - `LocalWebPreviewServer::sync_buffers(&self, workspace_root: &Path, files: HashMap<String, String>) -> StudioResult<()>`
  - `LocalWebPreviewServer::serve_and_launch(&self, workspace_root: &Path, relative_entry: &str, open_external_browser: bool) -> StudioResult<WebPreviewLaunchResult>`
  - Internal pure functions (unit-tested):
    - `transform_preview_html(html: &str, token: &str, workspace_root: &Path, overlay: &HashMap<String, Vec<u8>>, handles: &mut HashMap<String, PathBuf>) -> String`
    - `transform_preview_css(css: &str, workspace_root: &Path, overlay: &HashMap<String, Vec<u8>>, handles: &mut HashMap<String, PathBuf>) -> String`
    - `validate_external_image_path(path: &Path) -> Result<PathBuf, String>`
  - HTTP routes on `127.0.0.1:<port>`:
    - `GET /<rel>?__blaze_preview=1&token=<tok>` -> transformed HTML with `Referrer-Policy: no-referrer`
    - `GET /<rel>` (`.css` when preview active) -> CSS with workspace-first opaque external image rewrite
    - `GET /<rel>` (no `__blaze_preview`) -> unmodified file (overlay preferred over disk)
    - `GET /__blaze_ext_img/<opaque-id>` -> registered host image with `Content-Security-Policy: sandbox` and `X-Content-Type-Options: nosniff`

- [ ] **Step 1: Add `uuid.workspace = true` to `src-tauri/Cargo.toml` and write failing Rust unit tests in `src-tauri/src/web_preview.rs`**

Add `#[cfg(test)] mod tests` to `src-tauri/src/web_preview.rs` covering:
- `overlay_buffer_takes_precedence_over_disk_file`: writes `src/index.html` to temp dir, overlays unsaved HTML via `sync_buffers`, asserts HTTP `GET /src/index.html` returns overlay bytes.
- `html_transform_tags_lines_without_corrupting_script_or_style`: passes HTML with `<div class="container">`, `<img src="...">`, `<style>.a > .b { color: red; }</style>`, `<script>if (a < b && c > d) console.log("<p>");</script>`, and `<!-- <div> -->`; asserts `data-blaze-line="..."` appears on `<div>` and `<img>`, while `<script>`, `<style>`, and comment contents remain byte-identical (Review Focus #1).
- `html_and_css_workspace_first_image_rewrite_handles_turkish_and_spaces`: creates a temp image `Yapıştırılan resim.png` outside workspace and `/assets/logo.png` inside workspace; asserts `/assets/logo.png` stays untouched while `src="/.../Yapıştırılan resim.png"` and CSS `url("/.../Yapıştırılan resim.png")` rewrite to `/__blaze_ext_img/<opaque-id>` and resolve with `200 OK`, `Content-Security-Policy: sandbox`, `X-Content-Type-Options: nosniff` (Review Focus #2).
- `ext_img_rejects_unregistered_handles_symlinks_non_images_and_secret_dirs`: asserts unknown `/__blaze_ext_img/deadbeef` returns `404`/`403`, and `validate_external_image_path` rejects `.txt`, symlinks, `..`, and `/.ssh/key.png` / `/.gnupg/a.png` / `/.blaze-signing/a.png` (Review Focus #3).
- `preview_html_sets_no_referrer_and_injects_bridge_only_with_valid_token`: asserts `?__blaze_preview=1&token=<valid>` injects `blaze-live-console` / `blaze-inspect-select` bridge and `Referrer-Policy: no-referrer`, while missing or wrong token serves raw HTML without bridge.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cd /home/darkmorpheus/UniverseStudio && cargo test -p universe-studio-tauri web_preview::tests`
Expected: FAIL (missing `preview_token`, `sync_buffers`, `transform_preview_html`, `validate_external_image_path`).

- [ ] **Step 3: Implement upgraded `LocalWebPreviewServer` in `src-tauri/src/web_preview.rs` and update `frame-src` in `src-tauri/tauri.conf.json`**

- In `src-tauri/tauri.conf.json`, change ONLY `frame-src 'self' data: blob:;` to `frame-src 'self' data: blob: http://127.0.0.1:*;`.
- In `src-tauri/src/web_preview.rs`:
  - Store `session_token: String` (`Uuid::new_v4().simple().to_string()`), `overlay_files: Arc<Mutex<HashMap<String, Vec<u8>>>>`, and `ext_img_handles: Arc<Mutex<HashMap<String, PathBuf>>>` inside `RunningServer`.
  - Clear `overlay_files` and `ext_img_handles` whenever `active_root` changes.
  - Implement `sync_buffers` normalizing relative keys (rejecting `..` and blocked segments).
  - Expand `has_blocked_web_segment` / `validate_external_image_path` to also block `.config`, `.aws`, `.kube`, `.local/share/keyrings`, symlinks, non-image extensions, and files `> 25 MB`.
  - Expand `guess_mime` with `gif`, `avif`, `bmp`, `woff`, `woff2`, `ttf`, `otf`, `mp3`, `mp4`, `webm`, `map`.
  - Implement state-machine HTML line tagger (`data-blaze-line`) that skips `<script>...</script>`, `<style>...</style>`, `<!--...-->`, `<!...>`, and quoted attribute values; rewrites host-absolute image paths using workspace-first lookup into opaque handles; injects the console + inspect-element + scroll-restore bridge script before `</body>`.
  - Implement `transform_preview_css` for workspace `.css` `url(...)` values.
  - Update `write_http_response` to accept optional extra headers (`Referrer-Policy: no-referrer` on preview HTML; `Content-Security-Policy: sandbox` + `X-Content-Type-Options: nosniff` on `/__blaze_ext_img/<id>`).

- [ ] **Step 4: Run Rust tests across `universe-studio-tauri` and `universe-designer`**

Run: `cd /home/darkmorpheus/UniverseStudio && cargo test -p universe-studio-tauri web_preview::tests && cargo test -p universe-designer`
Expected: PASS (all new `web_preview` tests green AND existing `preview_inline_scripts_are_identical_and_match_tauri_csp_sha256` test green).

- [ ] **Step 5: Commit**

```bash
cd /home/darkmorpheus/UniverseStudio
git add src-tauri/Cargo.toml src-tauri/tauri.conf.json src-tauri/src/web_preview.rs
git commit -m "feat(preview): upgrade LocalWebPreviewServer with overlay buffers, opaque local images, and inspect bridge"
```

---

### Task 2: Backend IPC Commands (`studio_sync_preview_buffers` & `studio_pick_and_import_asset`) and TypeScript Bridge

**Files:**
- Modify: `src-tauri/src/ipc.rs:1160-1320`
- Modify: `src-tauri/src/lib.rs:84-100`
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/tauriBridge.ts:143-170` and `studioApi` method block

**Interfaces:**
- Consumes: `LocalWebPreviewServer::sync_buffers`, `ensure_active_workspace`, `validate_external_dialog_path`
- Produces:
  - Rust structs & helpers in `src-tauri/src/ipc.rs`:
    - `pub struct PickedAssetResult { pub relative_path: String, pub workspace_rel_path: String, pub copied_into_project: bool, pub file_name: String }` (`#[serde(rename_all = "camelCase")]`)
    - `pub(crate) fn sanitize_asset_filename(raw_name: &str) -> String`
    - `pub(crate) fn import_or_resolve_picked_asset(workspace_root: &Path, active_file_rel_path: &str, picked_path: &Path) -> StudioResult<PickedAssetResult>`
  - Tauri commands registered in `src-tauri/src/lib.rs`:
    - `ipc::studio_sync_preview_buffers(state, web_server, workspace_root: String, files: HashMap<String, String>) -> StudioResult<()>`
    - `ipc::studio_pick_and_import_asset(app, state, workspace_root: String, active_file_rel_path: String, asset_kind: String) -> StudioResult<Option<PickedAssetResult>>`
  - TypeScript types & methods in `src/engine/tauriBridge.ts`:
    - `WebPreviewLaunchResult.previewToken: string`
    - `PickedAssetResult { relativePath: string; workspaceRelPath: string; copiedIntoProject: boolean; fileName: string }`
    - `studioApi.studioSyncPreviewBuffers(workspaceRoot: string, files: Record<string, string>): Promise<void>`
    - `studioApi.studioPickAndImportAsset(workspaceRoot: string, activeFileRelPath: string, assetKind: 'image' | 'media' | 'any'): Promise<PickedAssetResult | null>`

- [ ] **Step 1: Write failing unit tests in `src-tauri/src/ipc.rs` for `sanitize_asset_filename` and `import_or_resolve_picked_asset`**

Add unit tests covering:
- `sanitize_asset_filename_normalizes_turkish_and_spaces`: `"Yapıştırılan resim.png"` -> `"yapistirilan-resim.png"`, `"Şehir & Güneş (1).JPG"` -> `"sehir-gunes-1.jpg"` (Review Focus #2).
- `import_asset_copies_external_by_extension_and_deduplicates`: external `.png` copied into `assets/images/yapistirilan-resim.png` with `relative_path == "../assets/images/yapistirilan-resim.png"` when active file is `src/index.html`; second import of same name creates `yapistirilan-resim-2.png`; external `.mp4` routes to `assets/media/`; external `.pdf` routes to `assets/`.
- `import_asset_inside_workspace_does_not_duplicate`: file already in `<workspace>/assets/hero.png` returns `copied_into_project == false` and `relative_path == "../assets/hero.png"`.
- `import_asset_rejects_symlinks_and_secret_paths`: symlink or `/.ssh/id_rsa` returns `Err(StudioError::InvalidPath { .. })`.

- [ ] **Step 2: Run tests to verify they fail**

Run: `cd /home/darkmorpheus/UniverseStudio && cargo test -p universe-studio-tauri ipc::tests`
Expected: FAIL (missing `sanitize_asset_filename` and `import_or_resolve_picked_asset`).

- [ ] **Step 3: Implement `studio_sync_preview_buffers`, `studio_pick_and_import_asset`, helpers, `lib.rs` registration, and `tauriBridge.ts` bindings**

- In `src-tauri/src/ipc.rs`:
  - Implement `sanitize_asset_filename` (Turkish transliteration + lowercase ASCII slug + preserved sanitized extension).
  - Implement `import_or_resolve_picked_asset`: reject symlinks (`symlink_metadata`), validate via `validate_external_dialog_path`, enforce 25 MB cap, detect if canonical picked path starts with canonical workspace root (if yes, compute relative POSIX path without copying; if no, route by extension into `assets/images/`, `assets/media/`, or `assets/`, write bytes via `O_NOFOLLOW` source read, deduplicate target filename `-2`, `-3`, compute POSIX relative path from `active_file_rel_path`'s parent directory).
  - Implement `studio_pick_and_import_asset` opening `app.dialog().file()` with appropriate extension filters (`image` / `media` / `any`) and delegating to `import_or_resolve_picked_asset`.
  - Implement `studio_sync_preview_buffers` validating workspace via `ensure_active_workspace` and calling `web_server.sync_buffers(&root, files)`.
- Register both commands in `src-tauri/src/lib.rs`.
- Update `universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/tauriBridge.ts`.

- [ ] **Step 4: Run Rust tests and TypeScript typecheck**

Run: `cd /home/darkmorpheus/UniverseStudio && cargo test -p universe-studio-tauri && npm --prefix universe-motion-studio-dec-15-2026-11-04-09-pm run lint`
Expected: PASS (all Rust tests green, `tsc --noEmit` exits 0).

- [ ] **Step 5: Commit**

```bash
cd /home/darkmorpheus/UniverseStudio
git add src-tauri/src/ipc.rs src-tauri/src/lib.rs universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/tauriBridge.ts
git commit -m "feat(ipc): add preview buffer sync and native asset picker import commands"
```

---

### Task 3: Pure Frontend Helpers (`livePreviewHelpers.ts`) with Unit Tests

**Files:**
- Create: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/livePreviewHelpers.ts`
- Create: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/livePreviewHelpers.test.ts`

**Interfaces:**
- Consumes: `ProjectFile` from `../types/ide`
- Produces (exported from `src/engine/livePreviewHelpers.ts`):
  - `export type AssetPickerKind = 'image' | 'media' | 'any';`
  - `export interface AssetCompletionContext { kind: AssetPickerKind; needsQuotes: boolean; quoteChar: '"' | "'" | ''; valuePrefix: string; replaceStartColumnOffset: number; }`
  - `export function isHtmlFilePath(filePath: string): boolean`
  - `export function isFreeformHtmlDocument(filePath: string, content: string, schemaNodeCount: number): boolean`
  - `export function shouldRunSchemaSyncOnSave(content: string): boolean`
  - `export function computeRelativeAssetPath(fromFileRelPath: string, toAssetRelPath: string): string`
  - `export function detectAssetCompletionContext(linePrefix: string, language: string): AssetCompletionContext | null`
  - `export function collectWorkspaceAssetCandidates(files: ProjectFile[], activeFilePath: string, kind: AssetPickerKind): Array<{ relativePath: string; workspacePath: string }>`

- [ ] **Step 1: Write failing tests in `src/engine/livePreviewHelpers.test.ts`**

Write `node:test` tests covering:
- `detectAssetCompletionContext` on:
  - `<img src=` (unquoted -> `needsQuotes: true`, `kind: 'image'`) (Review Focus #5)
  - `<img src="` and `<img src='../assets/` (`needsQuotes: false`, `kind: 'image'`, `valuePrefix: '../assets/'`)
  - `<video poster="` (`kind: 'image'`), `<source src="` (`kind: 'media'`), `<link rel="stylesheet" href="` (`kind: 'any'`), `<script src="` (`kind: 'any'`)
  - CSS `background-image: url(` and `background: url("./img` (`kind: 'image'`)
  - Non-asset contexts like `<div class="` or `const x = "foo` return `null`.
- `computeRelativeAssetPath`: `('src/index.html', 'assets/images/logo.png')` -> `'../assets/images/logo.png'`; `('index.html', 'assets/a.png')` -> `'assets/a.png'`; `('src/pages/home.html', 'src/img/bg.jpg')` -> `'../img/bg.jpg'`.
- `isFreeformHtmlDocument` & `shouldRunSchemaSyncOnSave`:
  - Bootstrap HTML without `@node` returns `isFreeformHtmlDocument === true` and `shouldRunSchemaSyncOnSave === false` even when `schemaNodeCount === 3` (Review Focus #4).
  - HTML containing `<!-- @node id="btn_1" ... -->` with `schemaNodeCount === 1` returns `isFreeformHtmlDocument === false` and `shouldRunSchemaSyncOnSave === true`.
- `collectWorkspaceAssetCandidates` filters by `kind` and returns sorted relative paths.

- [ ] **Step 2: Run test to verify it fails**

Run: `cd /home/darkmorpheus/UniverseStudio/universe-motion-studio-dec-15-2026-11-04-09-pm && npx tsx --test src/engine/livePreviewHelpers.test.ts`
Expected: FAIL (module not found).

- [ ] **Step 3: Implement `src/engine/livePreviewHelpers.ts`**

Implement all exported pure functions with zero DOM or Tauri runtime dependencies so they run identically in Node tests and browser/WebView.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd /home/darkmorpheus/UniverseStudio/universe-motion-studio-dec-15-2026-11-04-09-pm && npx tsx --test src/engine/livePreviewHelpers.test.ts src/engine/codeSync.test.ts && npm run lint`
Expected: PASS (all tests green, `tsc --noEmit` exits 0).

- [ ] **Step 5: Commit**

```bash
cd /home/darkmorpheus/UniverseStudio
git add universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/livePreviewHelpers.ts universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/livePreviewHelpers.test.ts
git commit -m "feat(editor): add pure helpers for freeform HTML detection and asset completion contexts"
```

---

### Task 4: Monaco `"Dosyalarda seç..."` Autocomplete & Native Asset Picker Integration

**Files:**
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/components/MonacoCodeEditor.tsx:27-437`
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/components/LeftCodePane.tsx:37-155` and `1115-1160`

**Interfaces:**
- Consumes: `detectAssetCompletionContext`, `collectWorkspaceAssetCandidates` (Task 3); `studioApi.studioPickAndImportAsset`, `PickedAssetResult` (Task 2)
- Produces:
  - `MonacoCodeEditorProps` additions:
    - `workspaceFiles?: ProjectFile[]`
    - `onAssetImported?: (result: PickedAssetResult) => void`
    - `onEditorMessage?: (level: 'info' | 'warn' | 'error', message: string) => void`
  - `LeftCodePaneProps` additions:
    - `onDraftsChanged?: (drafts: Record<string, string>) => void`

- [ ] **Step 1: Add Monaco asset completion provider and `universe.pickAssetFile` command in `MonacoCodeEditor.tsx`**

- Register a completion provider for `['html', 'javascript', 'typescript', 'css', 'scss']` scoped to the active model URI (`matchModel`) with `triggerCharacters: ['=', '"', "'", '/', '(', '.']`.
- Use `detectAssetCompletionContext(linePrefix, monacoLang)`.
- When context matches:
  - Compute exact replacement range covering `valuePrefix`.
  - If `workspaceRoot && isTauriRuntime()`, prepend pinned item:
    - `label: 'Dosyalarda seç...'`
    - `detail: 'Klasörlerden görsel/dosya seç ve yolu otomatik tamamla'`
    - `kind: monaco.languages.CompletionItemKind.Folder`
    - `sortText: '0000'`
    - `filterText: ctx.valuePrefix + ' Dosyalarda seç'` (so it remains visible even after typing partial text)
    - `insertText: ''` (leaves text untouched until the user picks a file; if the user cancels the dialog, the buffer stays byte-identical — Review Focus #5)
    - `command: { id: 'universe.pickAssetFile', title: 'Dosyalarda seç...', arguments: [{ lineNumber, replaceStartColumn, replaceEndColumn, needsQuotes: ctx.needsQuotes, assetKind: ctx.kind }] }`
  - Append workspace asset candidates from `collectWorkspaceAssetCandidates` with `sortText: '0001...'` and `insertText` wrapped in quotes when `ctx.needsQuotes` is true.
- Register the `universe.pickAssetFile` editor action/command on mount (using refs for latest `workspaceRoot`, `filePath`, `onAssetImported`, `onEditorMessage`):
  - Calls `studioApi.studioPickAndImportAsset(workspaceRoot, filePath, assetKind)`.
  - If `result === null`, does nothing (zero edit).
  - If `result` returned, replaces `[replaceStartColumn, replaceEndColumn]` with `needsQuotes ? \`"\${result.relativePath}"\` : result.relativePath`, places cursor at end of inserted path, invokes `onAssetImported?.(result)`.

- [ ] **Step 2: Wire `workspaceFiles`, `onAssetImported`, and `onDraftsChanged` in `LeftCodePane.tsx`**

- Emit `onDraftsChanged?.(draftsByPath)` whenever `draftsByPath` changes.
- Pass `workspaceFiles={project.files}`, `onAssetImported={(res) => { if (res.copiedIntoProject) onDiskReload?.(); onGitLog?.('success', res.copiedIntoProject ? \`Görsel projeye kopyalandı: \${res.workspaceRelPath}\` : \`Görsel yolu eklendi: \${res.relativePath}\`); }}`, and `onEditorMessage={onGitLog}` into `<MonacoCodeEditor>`.

- [ ] **Step 3: Verify TypeScript compilation and frontend build**

Run: `cd /home/darkmorpheus/UniverseStudio/universe-motion-studio-dec-15-2026-11-04-09-pm && npm run lint && npm run build`
Expected: PASS (`tsc --noEmit` exits 0, `vite build` succeeds).

- [ ] **Step 4: Commit**

```bash
cd /home/darkmorpheus/UniverseStudio
git add universe-motion-studio-dec-15-2026-11-04-09-pm/src/components/MonacoCodeEditor.tsx universe-motion-studio-dec-15-2026-11-04-09-pm/src/components/LeftCodePane.tsx
git commit -m "feat(monaco): add Dosyalarda sec asset picker completion provider for src/href/url"
```

---

### Task 5: Freeform HTML Save Protection, Live Buffer Sync & Auto-Preview Routing in `App.tsx`

**Files:**
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/App.tsx:188-220`, `1040-1125`, `2000-2100`

**Interfaces:**
- Consumes: `isFreeformHtmlDocument`, `shouldRunSchemaSyncOnSave`, `isHtmlFilePath` (Task 3); `studioApi.studioSyncPreviewBuffers` (Task 2); `LeftCodePane.onDraftsChanged` (Task 4)
- Produces (props passed to `RightDesignerPane`):
  - `activeFilePath: string`
  - `liveDraftBuffers: Record<string, string>`
  - `previewSyncRevision: number`
  - `onJumpToSourceLine: (filePath: string, line: number) => void`
  - `onLaunchExternalPreview: (entryRelPath: string) => void`

- [ ] **Step 1: Fix `handleCodeChangeAndSync` in `src/App.tsx` to protect freeform HTML from `ui.schema.json` overwrite**

- Replace `const hasVisualAnnotations = project.document.nodes.length > 0 || newContent.includes('@node');` with `const hasVisualAnnotations = shouldRunSchemaSyncOnSave(newContent);` (Review Focus #4).
- When `targetFile.isEntryUi && !hasVisualAnnotations && isHtmlFilePath(filePath)`, fall directly into the verbatim file-update + disk-write branch and log `"Serbest HTML korundu ve kaydedildi (ui.schema.json üzerine yazılmadı)."` instead of calling `applyProjectDocumentUpdate`.

- [ ] **Step 2: Add live buffer state, debounced `studioSyncPreviewBuffers`, auto-switch to `'live'`, and `onJumpToSourceLine` in `App.tsx`**

- Track `liveDraftBuffers` (`Record<string, string>`) updated from `LeftCodePane.onDraftsChanged`, plus `previewSyncRevision` counter incremented after `studioApi.studioSyncPreviewBuffers` resolves (250ms debounce for `.html`/`.htm`/`.css`/`.js` changes).
- Track `manualDesignerModeByFileRef` (`Record<string, boolean>`): when user explicitly clicks a mode tab (`onChangeDesignerMode`), mark that file as manually chosen; when opening or editing a freeform HTML file that hasn't been manually pinned to `design`/`blueprint`, auto-switch `designerMode` to `'live'`.
- Wire `onJumpToSourceLine(filePath, line)` to select `filePath` and set `highlightedLine` + `highlightReason` (`"Ön İzleme İnceleyici"`) so Monaco jumps directly to that line.
- Pass the new props to `<RightDesignerPane>`.

- [ ] **Step 3: Verify TypeScript compilation**

Run: `cd /home/darkmorpheus/UniverseStudio/universe-motion-studio-dec-15-2026-11-04-09-pm && npm run lint`
Expected: PASS (note: will pass once Task 6 accepts the new `RightDesignerPane` props — or add the prop types in `RightDesignerPane.tsx` in the same step if validating incrementally).

- [ ] **Step 4: Commit (combined cleanly with Task 6 or immediately after adding matching prop signature)**

---

### Task 6: Full-Pane Real-Browser Preview, Device Modes, Inspect Element & Preview Console in `RightDesignerPane.tsx`

**Files:**
- Modify: `universe-motion-studio-dec-15-2026-11-04-09-pm/src/components/RightDesignerPane.tsx:1-260`, `970-1250`, `1400-1500` (right dock visibility)

**Interfaces:**
- Consumes: `isFreeformHtmlDocument`, `isHtmlFilePath` (Task 3); `studioApi.studioLaunchWebPreview`, `studioApi.studioSyncPreviewBuffers` (Task 2); props from `App.tsx` (Task 5)
- Produces: Complete real-browser Live Preview UX inside `RightDesignerPane`

- [ ] **Step 1: Extend `RightDesignerPaneProps` and add Live Browser Preview state & loopback server lifecycle**

- Add props: `activeFilePath?: string`, `liveDraftBuffers?: Record<string, string>`, `previewSyncRevision?: number`, `onJumpToSourceLine?: (filePath: string, line: number) => void`, `onLaunchExternalPreview?: (entryRelPath: string) => void`.
- Resolve `activeHtmlFile`: if `activeFilePath` is `.html`/`.htm` use it, else fall back to project's `.html` entry file if present.
- Compute `activeHtmlContent` (from `liveDraftBuffers[path] ?? file.content`) and `isFreeformHtml = isFreeformHtmlDocument(path, content, project.document.nodes.length)`.
- Compute `useRealBrowserPreview = designerMode === 'live' && Boolean(activeHtmlFile) && isFreeformHtml`.
- When `useRealBrowserPreview && isTauriRuntime() && project.diskRootPath`:
  - Call `studioApi.studioSyncPreviewBuffers(...)` then `studioApi.studioLaunchWebPreview(project.diskRootPath, activeHtmlFile.path, false)` to get `{ url, port, previewToken }`.
  - Build iframe URL: `${url}?__blaze_preview=1&token=${encodeURIComponent(previewToken)}&rev=${liveRev}`.
- When `useRealBrowserPreview && (!isTauriRuntime() || !project.diskRootPath)`:
  - Fall back gracefully to `srcDoc={activeHtmlContent}` inside `<iframe sandbox="allow-scripts allow-forms allow-modals">`.
- Keep `@node`-annotated `html-css-ts` and native (`rust-gtk4`, `qt6-qml`, `csharp-winforms`) `designerRenderFrameworkPreview` + `onTriggerLiveEvent` path untouched when `!useRealBrowserPreview`.

- [ ] **Step 2: Wire secure `postMessage` listener (`origin + source + previewToken`) for Inspect Element and Preview Console**

- Listen for `message` events when `useRealBrowserPreview` is active:
  - Strictly verify `e.origin === livePreviewOrigin`, `e.source === liveIframeRef.current?.contentWindow`, and `e.data?.token === previewToken` (Review Focus #3).
  - On `blaze-live-console`: append `{ id, time, level, message, line }` to `previewConsoleEntries` (capped at 200 entries).
  - On `blaze-inspect-select`: if `typeof e.data.line === 'number' && e.data.line > 0`, call `onJumpToSourceLine?.(activeHtmlFile.path, e.data.line)`.
- Whenever `inspectMode` toggles or iframe `onLoad` fires, post `{ type: 'blaze-inspect-mode', token: previewToken, enabled: inspectMode }` to `liveIframeRef.current.contentWindow` targeting `livePreviewOrigin`.

- [ ] **Step 3: Implement Full-Pane Live Layout (hide Toolbox+Properties dock), Device Viewport Toolbar, Console Drawer, and Freeform `Tasarım` Notice**

- **Hide far-right WinForms Toolbox + Properties dock** (`!useRealBrowserPreview && (<aside ...>...</aside>)`) so Live Browser Preview gets 100% width; restoring it immediately in `Tasarım` / `Blueprint` or native/@node modes.
- In top toolbar when `useRealBrowserPreview` is active:
  - Device preset selector: `Serbest (%100)` (`free`), `Masaüstü (1280×800)`, `Tablet (768×1024)`, `Mobil (390×844)`.
  - `Öğeyi İncele` toggle button (`Crosshair` icon from `lucide-react`).
  - `Yenile` (`RefreshCw`) button + `Tarayıcıda Aç` (`ExternalLink`) button (only when `project.diskRootPath` is set).
- In preview surface when `useRealBrowserPreview`:
  - `devicePreset === 'free'`: render `<iframe ... className="w-full h-full border-0 block bg-white" />` filling 100% of the surface directly (no grid padding, no simulated titlebar, no `408×396` frame).
  - Fixed device presets (`desktop` / `tablet` / `mobile`): render centered bordered device frame scaled cleanly to fit or at user-selected zoom.
- At bottom of the live preview pane: collapsible **Ön İzleme Konsolu** bar (`Konsol (N)` with error count badge, expandable log list with clickable `:line` links to jump Monaco, and `Temizle` button).
- When `designerMode === 'design' && isFreeformHtml`: inside the empty canvas show a clean guidance banner (`"Bu dosya serbest HTML/CSS içeriyor — gerçek tarayıcı görünümü için Canlı Ön İzleme modunu kullanın."`) with a `"Canlı Ön İzlemeye Geç"` button.

- [ ] **Step 4: Run full verification suite (Rust + Node tests + TypeScript lint + Vite build)**

Run:
```bash
cd /home/darkmorpheus/UniverseStudio
cargo test --workspace
npm --prefix universe-motion-studio-dec-15-2026-11-04-09-pm run lint
npx --prefix universe-motion-studio-dec-15-2026-11-04-09-pm tsx --test \
  universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/codeSync.test.ts \
  universe-motion-studio-dec-15-2026-11-04-09-pm/src/engine/livePreviewHelpers.test.ts
npm --prefix universe-motion-studio-dec-15-2026-11-04-09-pm run build
```
Expected: ALL tests and builds PASS with 0 errors.

- [ ] **Step 5: Commit**

```bash
cd /home/darkmorpheus/UniverseStudio
git add universe-motion-studio-dec-15-2026-11-04-09-pm/src/App.tsx universe-motion-studio-dec-15-2026-11-04-09-pm/src/components/RightDesignerPane.tsx
git commit -m "feat(preview): add full-pane live browser preview, device modes, inspect-to-line, and console drawer"
```

---

### Verification & Packaging Gate (Post-Implementation)

After all 6 tasks pass unit tests and `vite build`:
1. Run `trust-reviewer` read-only audit on the entire git diff in `/home/darkmorpheus/UniverseStudio`.
2. Build & run the live Tauri app (or verify in live browser + real Tauri binary) with the exact Bootstrap 4.6.2 + local image test case from the user's screenshot, testing:
   - Pasted Bootstrap HTML renders yellow/dark containers and rounded/circle/thumbnail images immediately in full-pane Live Preview.
   - `Ctrl+S` preserves raw HTML without `ui.schema.json` overwrite.
   - Typing `<img src=` shows `"Dosyalarda seç..."`, picking an image copies it to `assets/images/` and completes the relative path.
   - `Öğeyi İncele` click jumps Monaco to the element's source line.
3. If packaging into BlazeOS (`BlazeFedora/packaging/specs/universe-motion-studio.spec`), note that a fresh RPM build + QEMU BIOS & UEFI verification (`LC_ALL=tr_TR.UTF-8 python3 -m tests.e2e.run_e2e --all --firmware both`) is required before considering the BlazeOS ISO updated.
