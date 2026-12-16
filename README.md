# Universe Motion Studio (Blaze Studio)

**Universe Motion Studio**, **Rust + Tauri 2 + Monaco Editor + Tree-sitter + LSP + GDB/MI + BlazeAI Motion** mimarisi üzerine inşa edilmiş, çevrimdışı öncelikli, çok dilli ve görsel tasarımcı destekli modern bir masaüstü IDE'sidir.

---

## Temel Özellikler

- **Gerçek Rust Çekirdeği & Modüler Cargo Workspace:**
  - `universe-core`: Çapraz platform yol çözümleme (`$HOME` / XDG), yapılandırma (`studio.toml`), SDK keşfi.
  - `universe-fs`: Path-traversal ve symlink kaçışlarına karşı korumalı dosya sistemi, proje oluşturma/açma ve `notify` tabanlı canlı dosya izleyici.
  - `universe-pty`: `portable-pty` + Tokio ile gerçek etkileşimli Bash/Fish/Zsh terminali, `xterm.js` entegrasyonu ve kullanıcı/AI oturum izolasyonu.
  - `universe-git`: `git2` ile `refs/blaze/checkpoints/` altında `HEAD` ve çalışma ağacını bozmayan güvenli checkpoint, planlı geri yükleme ve TOCTOU koruması.
  - `universe-lsp`: Gerçek JSON-RPC (`Content-Length` UTF-8) istemcisi ile **rust-analyzer** ve **TypeScript Language Server** entegrasyonu (diagnostics, completion, hover, definition, references, onaylı rename & code actions).
  - `universe-designer`: Tree-sitter artımlı AST ayrıştırma, çift yönlü **Kod ↔ Görsel Tasarım** senkronizasyonu (`@blaze-user-code` blok koruması), `sandbox="allow-scripts"` izole WebView DOM ön izlemesi ve **GTK4 (Libadwaita)** / **Qt 6 (Quick Controls)** yerel ön izleme desteği.
  - `universe-blazeai`: **Blaze AI Motion** köprüsü (**Persephone**, **Stolas**, **Köz** karakterleri, symlink korumalı hafıza bağlamı, gerçek Ollama NDJSON & llama.cpp SSE streaming, tek kullanımlık token + otomatik Git checkpoint korumalı diff uygulaması).
  - `universe-debugger`: Onay kapılı gerçek **GDB/MI** hata ayıklayıcı (breakpoint, step, continue, stack, ifade değerlendirme).
  - `universe-toolchain` & `universe-plugins`: Cargo, npm, .NET SDK (C#), Android (`adb`/`gradle`), GDB, `rpmbuild` araç zinciri ve `.blaze/plugins` / `~/.config/universe-studio/plugins` eklenti sistemi.

---

## Kurulum ve Çalıştırma (Geliştirme)

### Gereksinimler
- Rust toolchain (`cargo`, `rustc`)
- Node.js & `npm`
- Fedora / BlazeOS sistem bağımlılıkları: `webkit2gtk4.1-devel`, `gtk3-devel`, `git`, `gdb` (opsiyonel: `rust-analyzer`, `typescript-language-server`, `rpm-build`)

### Başlatma
```bash
# Frontend bağımlılıklarını kur
npm --prefix universe-motion-studio-dec-15-2026-11-04-09-pm install

# Rust workspace testlerini çalıştır
cargo test --workspace

# Masaüstü uygulamasını geliştirme modunda başlat
cd src-tauri && cargo tauri dev
```

### Fedora / BlazeOS `.rpm` Paketleme
```bash
./packaging/build-rpm.sh
```

---

## Örnek Projeler ve Profesyonel Kullanım
Çok dilli örnek projeler `examples/` altında, profesyonel iş akışları ise [docs/PROFESSIONAL_USE_CASES.md](docs/PROFESSIONAL_USE_CASES.md) dosyasında yer alır:
- `examples/blaze-rust-cli` — Rust CLI & telemetri
- `examples/nexus-ts-dashboard` — TypeScript + React TSX + Visual Designer
- `examples/sentinel-c-gdb` — C99 + Python + GDB/MI hata ayıklama
- `examples/aura-gtk4-app` — Rust GTK4 / Libadwaita
- `examples/vortex-qt6-qml` — Qt 6 / QML

---

## Lisanslama Politikası

Bu proje **MIT Lisansı** ([LICENSE](LICENSE)) ile lisanslanmıştır.

Büyük kod editörlerinin izlediği lisanslama yaklaşımıyla uyumlu olarak:
- **VS Code (`microsoft/vscode`):** Açık kaynak IDE çekirdeği **MIT** lisansı altındadır; resmi marka ve dağıtım paketleri ayrı ürün lisansıyla sunulur.
- **Android Studio / IntelliJ IDEA Community:** Açık kaynak tabanı **Apache-2.0** lisansı kullanır.
- **Visual Studio:** Tamamen kapalı kaynak ticari/ücretsiz EULA modelini kullanır.

Universe Motion Studio'nun açık kaynak çekirdeği ve tüm workspace crate'leri **MIT** ile özgürce incelenebilir ve geliştirilebilir; resmi **BlazeOS / Blaze AI Motion** marka varlıkları ve dağıtım paketleri BlazeOS proje yönergelerine tabidir.
