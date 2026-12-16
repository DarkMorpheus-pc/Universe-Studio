# Universe Motion Studio — Aşama 0 Mimari, IPC ve UI Schema Sözleşmesi

Bu doküman, konsept UI prototipinin (`universe-motion-studio-dec-15-2026-11-04-09-pm`) Tauri 2 + Rust çekirdekli tam kapsamlı bir IDE'ye dönüştürülmesi için **Aşama 0** denetimini ve teknik sözleşmelerini tanımlar.

---

## 1. Mevcut Prototipteki Sahte / Simüle Etkileşimlerin Envanteri

| Bileşen / Dosya | Mevcut Simülasyon | Gerçek Rust Karşılığı (Aşama) |
| :--- | :--- | :--- |
| `WelcomeAndInstaller.tsx` (`INITIAL_WORKLOADS`) | Sabit `installed: true/false` ve `setTimeout` ile sahte kurulum çubuğu (`App.tsx:293-329`) | Sistem `$PATH` / `pkg-config` / `rustc` / `node` / `dotnet` / `adb` taraması + paket yöneticisi yürütücüsü (**Aşama 1–2**) |
| `WelcomeAndInstaller.tsx` (`recentProjects`) | 4 adet sabit son proje listesi | `$XDG_DATA_HOME/universe-motion-studio/recent_projects.json` + gerçek disk doğrulaması (**Aşama 2**) |
| `ProjectWizardModal.tsx` (`locationDir`) | Sabit `/home/blaze/Projects` dizini | `dirs::home_dir()` / Tauri Native Folder Picker dialog (**Aşama 2**) |
| `LeftCodePane.tsx` (`<textarea>`) | Düz `<textarea>`, satır numarası div'i, sabit `LSP: Aktif` yazısı | **Monaco Editor** + `tree-sitter` sözdizimi + `tokio` JSON-RPC **LSP** diagnostics/completion (**Aşama 2 & 4**) |
| `LeftCodePane.tsx` (Explorer & Checkpoints) | Bellekteki 4 sanal dosya ve JS state `GitCheckpoint[]` | `notify` dosya izleyici + gerçek dosya ağacı + `git2` gerçek Git commit/ref/revert (**Aşama 2–3**) |
| `IdeTopToolbar.tsx` (`Derle`, `Çalıştır`, `Debug/Release`) | `appendLog` basan sahte derleme, `designerMode='live'` yapan çalıştırma | `cargo build/run`, `vite dev/build`, `dotnet build` süreç yöneticisi + canlı log stream (**Aşama 2 & 5**) |
| `BottomPanels.tsx` (`Terminal`) | `if/else` string eşleştiren sahte komut kutusu | `portable-pty` gerçek PTY oturumu + `xterm.js` frontend (**Aşama 3**) |
| `BottomPanels.tsx` (`LSP & AST Analizi`) | Sabit `0 Hata` yazısı | Gerçek LSP `textDocument/publishDiagnostics` listesi ve tıklanabilir hata atlama (**Aşama 4**) |
| `BottomPanels.tsx` & `codeSync.ts` (`BlazeAI`) | 4 adet Türkçe anahtar kelimeye bakan sabit `if/else` | **Blaze AI Motion Köprüsü**: `~/.local/share/solarui/blazeai/` yerel modelleri + Ollama/llama.cpp + API sağlayıcıları + kullanıcı hafızası (**Aşama 6**) |
| `codeSync.ts` (`generateProjectFiles`) | `html-css-ts`, `vue-sfc`, `rust-egui`, `flutter-dart`, `android-xml` için React TSX üretimi | Her framework için ayrı şablon + Tree-sitter AST çift yönlü ayrıştırıcı/üretici (**Aşama 4–5 & 7**) |

---

## 2. Frontend ↔ Rust (Tauri 2) IPC Sözleşmesi

Tüm IPC komutları `Result<T, StudioError>` döner. `StudioError`: `{ code: string, message: string, details?: string }`.
Yüksek hacimli çıktılar (terminal, build, AI token stream, LSP diagnostics, dosya değişiklikleri) Tauri Event (`app.emit`) üzerinden akar.

### 2.1. Proje & Dosya Sistemi (`universe-fs`)
- `project_create(req: CreateProjectRequest) -> ActiveProjectDiskInfo`
  - Diskte proje iskeletini (`Cargo.toml` / `package.json`, `ui.schema.json`, giriş UI dosyası, `.gitignore`, başlangıç Git commit'i) oluşturur.
- `project_open(root_path: String) -> ActiveProjectSnapshot`
  - Klasörü açar, `notify` dosya izleyicisini başlatır, son projeler listesine ekler.
- `fs_read_tree(root_path: String) -> Vec<FileTreeNode>`
- `fs_read_file(path: String) -> FileContentResponse`
- `fs_write_file(path: String, content: String) -> FileWriteResult`
- `fs_create_entry(parent: String, name: String, is_dir: bool) -> ()`
- `fs_rename_entry(old_path: String, new_path: String) -> ()`
- `fs_delete_entry(path: String) -> ()`
- **Event `fs://changed`**: `{ kind: "create" | "modify" | "remove", paths: string[] }`

### 2.2. SDK & Ortam Algılama (`universe-core`)
- `sdk_probe_environment() -> Vec<WorkloadProbeStatus>`
  - Sistemdeki `rustc`, `cargo`, `rust-analyzer`, `node`, `typescript-language-server`, `pkg-config --modversion gtk4`, `qt6`, `slint-lsp`, `dotnet`, `adb`, `flutter`, `ollama` varlığını gerçek olarak kontrol eder.
- `sdk_install_component(component_id: String) -> String` (task id döner, progress event yayar)
- **Event `sdk://progress`**: `{ task_id: string, progress: number, status_text: string, done: boolean }`

### 2.3. Gerçek Terminal (`universe-pty`)
- `pty_spawn(cwd: String, cols: u16, rows: u16) -> String` (`session_id`)
- `pty_write(session_id: String, data: String) -> ()`
- `pty_resize(session_id: String, cols: u16, rows: u16) -> ()`
- `pty_kill(session_id: String) -> ()`
- **Event `pty://output`**: `{ session_id: string, chunk_base64: string }`

### 2.4. Git & Checkpoint Motoru (`universe-git`)
- `git_status(repo_root: String) -> GitStatusSummary`
- `git_list_checkpoints(repo_root: String, limit: usize) -> Vec<GitCommitCheckpoint>`
- `git_create_checkpoint(repo_root: String, label: String) -> GitCommitCheckpoint`
- `git_diff_working(repo_root: String, file_path?: String) -> Vec<FileDiff>`
- `git_restore_checkpoint(repo_root: String, commit_oid: String) -> ()`

### 2.5. Dil Zekası & AST (`universe-lsp` & `universe-designer`)
- `lsp_start(language: String, root_path: String) -> String` (`server_id`)
- `lsp_did_open(server_id: String, path: String, language_id: String, text: String) -> ()`
- `lsp_did_change(server_id: String, path: String, version: i32, text: String) -> ()`
- `lsp_completion(server_id: String, path: String, line: u32, col: u32) -> Vec<CompletionItem>`
- `lsp_goto_definition(server_id: String, path: String, line: u32, col: u32) -> Vec<Location>`
- **Event `lsp://diagnostics`**: `{ path: string, diagnostics: Diagnostic[] }`
- `ast_sync_code_to_schema(framework: FrameworkKind, code: String, current_doc: VisualDocument) -> AstSyncResult`
- `ast_apply_schema_to_code(framework: FrameworkKind, doc: VisualDocument, existing_code: String) -> CodeGenResult`

### 2.6. Blaze AI Motion Köprüsü (`universe-blazeai`)
> **Güvenlik Kuralı:** Sabit `/home/<user>` yolu yazılmaz; `dirs::data_local_dir()` + `"solarui/blazeai"` ile dinamik çözülür. API anahtarları asla Frontend'e gönderilmez; yalnızca Rust tarafında güvenli depodan okunur ve Frontend'e `{ provider, has_api_key, models }` meta verisi döner.

- `blaze_motion_discover() -> BlazeMotionCapabilities`
  - **Yerel Modeller:** `$XDG_DATA_HOME/solarui/blazeai/ollama-models/manifests/...` ve çalışan Ollama `/api/tags` üzerinden gerçek modelleri listeler (ör. `qwen3.5:9b`, `qwen3.5:4b`, `deepseek-coder:6.7b`).
  - **API Modelleri:** Blaze AI Motion ayarlarında/kasasında geçerli API sağlayıcısı varsa uyumlu API modellerini (Gemini / OpenAI / Anthropic / Özel OpenAI-uyumlu uç nokta) listeye ekler.
  - **Hafıza Durumu:** `brain/memory.md`, `memory.json` ve `brain/wiki/index.md` varlığını raporlar.
- `blaze_motion_get_memory_summary() -> UserMemoryContext`
  - Kullanıcının adını/tercihlerini ve aktif proje bilgisini sistem istemine enjekte edilmek üzere özetler.
- `blaze_motion_remember(fact: String, category: "user" | "project" | "decision") -> ()`
  - Yeni kalıcı bilgiyi Blaze AI Motion hafıza katmanına (`brain/memory.md` / `wiki/`) işler.
- `blaze_motion_chat(req: BlazeChatRequest) -> String` (`request_id`)
  - Aktif model (Yerel Ollama / llama.cpp veya API), izin seviyesi (`0..4`), kullanıcı hafızası ve açık dosya/UI Schema bağlamıyla akış başlatır.
- **Event `blazeai://stream`**: `{ request_id: string, delta: string, done: boolean, proposed_patch?: PendingAiPatch }`
- `blaze_motion_apply_patch(repo_root: String, patch: PendingAiPatch) -> ApplyPatchResult`
  - Otomatik Git checkpoint alır, dosyayı atomik yazar, Seviye 4 ise derleme/AST doğrulaması çalıştırır.

---

## 3. UI Schema v1 (`universe-visual-document-v1`) Tasarımı

Mevcut düz `nodes: VisualNode[]` yapısı, **Aşama 5–7** gereksinimlerini karşılayacak şekilde hiyerarşik, yerleşim-farkında (layout-aware) ve animasyon ("Motion") destekli hale getirilir:

```json
{
  "$schema": "https://blazeos.local/schemas/universe-visual-document-v1.json",
  "version": "1.0.0",
  "projectName": "BlazeAuthPortal",
  "packageId": "com.blaze.webportal",
  "framework": "react-tsx",
  "document": {
    "canvasTitle": "BlazeAuthPortal — Görsel Pencere",
    "canvasWidth": 408,
    "canvasHeight": 396,
    "canvasBackground": "#14161B",
    "layoutMode": "absolute",
    "nodes": [
      {
        "id": "login_button",
        "type": "Button",
        "text": "Oturum Aç",
        "layout": {
          "mode": "absolute",
          "x": 40,
          "y": 222,
          "width": 168,
          "height": 44,
          "anchors": ["left", "top"],
          "zIndex": 1
        },
        "visible": true,
        "enabled": true,
        "properties": {
          "background": "#3B4252",
          "textColor": "#FFFFFF",
          "borderRadius": 8,
          "fontSize": 14,
          "align": "center"
        },
        "events": {
          "click": "handleLogin"
        },
        "motion": {
          "hoverScale": 1.02,
          "transitionMs": 180,
          "easing": "cubic-bezier(0.2, 0.8, 0.2, 1)"
        },
        "children": []
      }
    ]
  }
}
```

### Temel Şema Kuralları
1. **Geriye Uyumluluk:** `x/y/width/height` alanları `layout` altından veya düz alandan okunabilir (migration helper).
2. **İç İçe Kapsayıcılar (`children`):** `Card`, `Panel`, `Row`, `Column`, `Grid` bileşenleri alt bileşen tutabilir.
3. **Çift Yönlü Kod Eşleme:** Her bileşen kaynak dosyada `id` üzerinden Tree-sitter AST düğümüne veya `@node id="..."` işaretçisine bağlanır; `@blaze-user-code:start` / `@blaze-user-code:end` bloklarına asla dokunulmaz.

---

## 4. Aşama 1 Cargo Workspace Hedef Yapısı

```text
UniverseStudio/
├── Cargo.toml                  # Workspace root
├── crates/
│   ├── universe-core/          # Ortak tipler, hata yönetimi, config, SDK tarayıcı
│   ├── universe-fs/            # Proje şablonları, dosya ağacı, notify izleyici
│   ├── universe-pty/           # portable-pty oturum yöneticisi
│   ├── universe-git/           # git2 durum, diff, checkpoint, geri yükleme
│   ├── universe-lsp/           # tokio JSON-RPC LSP istemcisi & tree-sitter
│   ├── universe-designer/      # UI Schema v1, framework kod üreteçleri & AST sync
│   └── universe-blazeai/       # Blaze AI Motion köprüsü (Ollama, API, brain/memory)
├── src-tauri/                  # Tauri 2 masaüstü kabuğu & IPC komutları
└── frontend/                   # Konsept UI + Monaco Editor + xterm.js
```
