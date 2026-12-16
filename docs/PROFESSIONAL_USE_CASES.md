# Universe Motion Studio (Blaze Studio) — Profesyonel Kullanım Senaryoları

Bu belge, **Universe Motion Studio**'nun (Tauri 2 + Rust + Monaco + Tree-sitter + LSP + GDB/MI + BlazeAI Motion) gerçek projelerde profesyonel ekipler ve geliştiriciler tarafından nasıl kullanılacağını, önerilen proje adlandırma kurallarını ve çok dilli örnek yapıları özetler.

---

## 1. Önerilen Proje Adları ve Dizin Yapısı

| Proje Adı | Klasör | Dil / Çerçeve | Kullanım Alanı |
| :--- | :--- | :--- | :--- |
| **BlazeRustCli** | `examples/blaze-rust-cli` | Rust (`cargo`) | Sistem CLI, telemetri toplayıcı, yüksek performanslı servis araçları |
| **NexusTsDashboard** | `examples/nexus-ts-dashboard` | TypeScript + React TSX | Web arayüzü, görsel designer + Tree-sitter çift yönlü AST senkronizasyonu |
| **SentinelCGdb** | `examples/sentinel-c-gdb` | C99 + Python doğrulama | Düşük seviye bellek/sağlama toplamı modülleri ve GDB/MI adım adım hata ayıklama |
| **AuraGtk4App** | `examples/aura-gtk4-app` | Rust + GTK4 / Libadwaita | BlazeOS / GNOME yerli masaüstü uygulamaları |
| **VortexQt6Qml** | `examples/vortex-qt6-qml` | Qt 6 / QML | KDE / Wayland uyumlu yerli kontrol panelleri |

---

## 2. Profesyonel İş Akışı Senaryoları

### Senaryo A — Sistem Mühendisliği ve Çoklu Crate Rust Geliştirme
1. **Proje Açılışı & LSP:** `Cargo.toml` içeren proje açıldığında `rust-analyzer` yalnızca kullanıcı onayıyla (`Başlat`) devreye girer.
2. **Güvenli Yeniden Adlandırma (Rename):** Bir sembol yeniden adlandırılırken önce tüm crate'leri kapsayan **önizleme modalı** açılır; diskte beklenmeyen değişiklik varsa TOCTOU koruması işlemi durdurur.
3. **Derleme & Hata Ayıklama:** **Araçlar & Debug** sekmesinden `Derle (Build)` çalıştırılır, ardından **Hata Ayıklama (GDB)** alt sekmesinde binary yolu girilip breakpoint ve değişken incelemesi (`-data-evaluate-expression`) yapılır.

### Senaryo B — Görsel Web Tasarımı + Çift Yönlü Tree-sitter AST Senkronizasyonu
1. **Tasarım ↔ Kod:** `examples/nexus-ts-dashboard/src/App.tsx` üzerinde Toolbox'tan bileşen eklendiğinde veya Properties panelinden metin/konum değiştirildiğinde `src/App.tsx` ve `ui.schema.json` aynı anda güncellenir.
2. **Özel Kod Koruması:** `// @blaze-user-code:start ... // @blaze-user-code:end` arasındaki iş mantığı görsel senkronizasyon sırasında asla silinmez.
3. **İzole Canlı Ön İzleme:** **Canlı Ön İzleme** modu, `sandbox="allow-scripts"` (`allow-same-origin` olmadan) izole WebView `iframe` içinde gerçek DOM olaylarını IDE Çıktı konsoluna aktarır.

### Senaryo C — BlazeAI Motion Karakterleri ile Kontrollü Kod Düzenleme
1. **Karakter Seçimi:**
   - **Persephone:** Sıcak, hızlı problem netleştirme ve kullanıcı dostu mimari rehberlik.
   - **Stolas:** Adım adım algoritma, matematik ve sistem mimarisi öğretimi.
   - **Köz:** Kısa, keskin, doğrudan kök nedene odaklanan kod ve sistem çözümü.
2. **Yerel Akış & Güvenlik Kapısı:** Ollama (`/api/chat`) veya llama.cpp (`/v1/chat/completions`) üzerinden canlı token akışı sağlanır. **Seviye 2 (Diff & Onay)** modunda önerilen her değişiklik `BlazeEditPlanStore` üzerinden tek kullanımlık token ile doğrulanır, onay anında otomatik **Git Checkpoint (`refs/blaze/checkpoints/`)** alınır ve `universe-fs` katmanından diske yazılır.

### Senaryo D — Git Checkpoint ile Sıfır Riskli Deneysel Geliştirme
1. Çalışma ağacı kirli (staged + unstaged + untracked dosyalar) iken bile `HEAD` veya branch geçmişini bozmadan `refs/blaze/checkpoints/` altında anlık görüntü alınır.
2. Geri yükleme öncesi mevcut durum için otomatik `pre-restore` checkpoint'i oluşturulur; kaydedilmemiş Monaco taslakları kullanıcı onayı olmadan silinmez.

---

## 3. Fedora / BlazeOS `.rpm` Paketleme
```bash
./packaging/build-rpm.sh
```
Betik, sabit kullanıcı yolu (`/home/<user>`) kullanmadan frontend derlemesini alır ve `cargo tauri build --bundles rpm` ile `.rpm` kurulum paketini üretir.
