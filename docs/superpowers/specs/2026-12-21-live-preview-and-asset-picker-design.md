# Universe Motion Studio: Canli Tarayici On Izleme ve Gorsel Dosya Secici Tasarimi

**Tarih:** 2026-12-21  
**Hedef Depo:** `/home/darkmorpheus/UniverseStudio` (BlazeOS `universe-motion-studio` paketi)  
**Secilen Yaklasim:** Yaklasim A — Dahili Yerel Loopback Sunucu (`LocalWebPreviewServer`) + Akilli Canli On Izleme + Monaco "Dosyalarda sec..." Varlik Secici

---

## 1. Amac ve Problem Tanimi

Universe Motion Studio'da kullanicilar dis kaynaktan (ornegin okul odevi, Bootstrap/Tailwind ornegi, hazir HTML/CSS sablonu) serbest HTML/CSS/JS kodu kopyalayip `src/index.html` icine yapistirdiginda sagdaki on izleme paneli bos kaliyor (`Form Bilesenleri (0)`).

Mevcut kok nedenler:
1. `RightDesignerPane.tsx` ve `crates/universe-designer/src/sync.rs` hem **Tasarim** hem **Canli On Izleme** modlarinda gercek HTML dosyasini degil, yalnizca `ui.schema.json` icindeki `@node` isaretli dugumleri ciziyor.
2. `src/App.tsx` (`handleCodeChangeAndSync`) kayit aninda `project.document.nodes.length > 0 || newContent.includes('@node')` kosulunu kullandigi icin, onceden dugum iceren bir projeye serbest HTML yapistirilip kaydedildiginde `applyProjectDocumentUpdate()` yapistirilan HTML'i eski şemadan yeniden uretip ezebiliyor.
3. `src-tauri/tauri.conf.json` icindeki siki CSP (`style-src 'self' 'unsafe-inline'`, `img-src 'self' data: blob:`) harici CSS CDN'lerini (ornegin `cdn.jsdelivr.net` uzerinden Bootstrap) engelliyor.
4. `srcDoc` tabanli izole iframe icinde `<img src="/home/.../resim.png">` gibi yerel disk yollari guvenlik geregi yuklenemiyor.
5. Editorde `<img src=` yazarken kullanicinin proje icinden veya dosya yoneticisinden hizlica gorsel secip yolu otomatik tamamlayabilecegi bir akis bulunmuyor.

**Beklenen Sonuc:**
- Kullanici serbest HTML/CSS/Bootstrap/JS kodu yapistirdiginda sag panel bunu gercek bir tarayicida nasil gorunecekse birebir canli on izlemeli; Canli On Izleme modunda sagdaki WinForms Toolbox + Properties paneli gizlenip `Serbest` modda on izleme sag alanin %100'unu gercek tarayici gorunumu olarak kaplamali.
- Kod yazarken `src=`, `href=` veya CSS `url(` icinde onerilerin en ustunde **"Dosyalarda sec..."** secenegi cikmali; tiklandiginda yerel dosya secici acilip secilen gorsel/medya yolu koda otomatik yerlestirilmeli.

---

## 2. Hedefler, Hedef Disi Alanlar ve Anti-Hedefler

### Hedefler
- Mevcut `src-tauri/src/web_preview.rs` (`LocalWebPreviewServer`) uzerine insa ederek sifir yeni Rust bagimliligiyla gercek tarayici on izlemesi sunmak.
- Disaridan yapistirilan HTML/CSS/JS/Bootstrap/Tailwind kodunu (harici CDN'ler, inline `<style>`/`<script>`, goreli dosyalar ve yerel mutlak gorsel yollari dahil) anlik olarak dogru goruntulemek ve kayit aninda ham HTML'i `ui.schema.json` ile ezmemek.
- Kaydedilmemis Monaco buffer degisikliklerini diske yazmaya zorlamadan canli (debounced) on izlemeye yansitmak.
- Canli On Izleme modunda sagdaki Toolbox + Properties panelini gizleyip tam alan tarayici deneyimi sunmak; ust cubuga **Cihaz Boyutu** (`Serbest`, `Masaustu 1280x800`, `Tablet 768x1024`, `Mobil 390x844`), **Ogeyi Incele** (tiklayinca Monaco'da kaynak satira zipla), **Yenile**, **Harici Tarayicida Ac** ve daraltilabilir **On Izleme Konsolu** eklemek.
- Monaco'da HTML/JSX/CSS varlik baglamlarinda (`src=`, `href=`, `poster=`, `url(`) **"Dosyalarda sec..."** ogesi + calisma alanindaki mevcut varlik onerileri sunmak.
- Proje disindan secilen dosyalari turune gore proje altina (`assets/images/`, `assets/media/`, `assets/`) kopyalayip aktif dosyaya gore temiz goreli yol yazmak (proje icinden secilenleri kopyalamadan dogrudan goreli yol olarak eklemek).
- Mevcut `@node` tabanli surukle-birak `Tasarim`, `Blueprint` ve native/web `@node` canli olay simulasyonlarini (`onTriggerLiveEvent`) bozmadan korumak.

### Hedef Disi (Non-Goals)
- Serbest yapistirilmis Bootstrap/CSS HTML'ini `ui.schema.json` icindeki mutlak koordinatli (`left/top`) surukle-birak kutularina donusturmek.
- Tam kapsamli bir bundler (Vite/esbuild) gommek; bu faz saf HTML/CSS/JS ve statik web varliklarinin gercek tarayici on izlemesine odaklanir.
- Ana Tauri penceresinin `script-src`, `style-src` veya `img-src` CSP kurallarini gevsetmek.

### Anti-Hedefler (Basarisizlik Sayilacak Durumlar)
- Ana IDE penceresine `'unsafe-eval'` veya `https:` script/style izni acarak Tauri WebView guvenligini dusurmek.
- On izleme iframe'i icindeki ucuncu taraf/CDN veya kullanici betiklerinin keyfi bir `?path=` parametresiyle `$HOME` altindaki baska gorsel/dosyalari tarayip sizdirabilmesi.
- Sembolik baglar, gizli dizinler (`.ssh`, `.gnupg`, `.blaze-signing`, `.config`, `.aws`, `.kube`, `.local/share/keyrings`, `blazeai_secrets.json`) veya gorsel olmayan dosyalarin harici gorsel ucu uzerinden okunabilmesi.
- Yapistirilan serbest HTML'in `Ctrl+S` kaydinda `ui.schema.json` tarafindan ezilmesi.
- Mevcut `native_designers.rs` SHA-256 CSP testinin veya `codeSync.test.ts` testlerinin kirilmasi.

---

## 3. Kisitlamalar ve Degismezler

- **Sifir Yeni Rust Crate:** `src-tauri/Cargo.toml` icinde zaten bulunan `tokio`, `serde`, `serde_json`, `tauri-plugin-dialog`, `libc` ve workspace icindeki `uuid` (workspace'ten `src-tauri`'ye eklenebilir) disinda yeni dis bagimlilik eklenmez.
- **Siki IDE CSP Korumasi:** `src-tauri/tauri.conf.json` icinde **yalnizca** `frame-src` kuralina `http://127.0.0.1:*` eklenir. Mevcut `script-src` SHA-256 hash'i (`'sha256-utNTgMug1USbbk0KFPtrn96tyroo7nsxgt3vJP+QoWY='`) korunur.
- **Sifir Emoji ve Sifir Sabit Kullanici Yolu:** Kaynak kodlarda ve UI metinlerinde emoji ve sabit `/home/<kullanici>` yolu kullanilmaz.
- **Proje ve Paketleme Uyumlulugu:** Degisiklikler `/home/darkmorpheus/UniverseStudio` icinde yapilir; BlazeOS RPM paketleme ve QEMU dogrulama kurallari gecerlidir.

---

## 4. Degerlendirilen Yaklasimlar

| Yaklasim | Ozet | Artilar | Eksiler | Karar |
| :--- | :--- | :--- | :--- | :--- |
| **A: Dahili Loopback Sunucu + Akilli Canli On Izleme** | Mevcut `LocalWebPreviewServer` (`127.0.0.1:<port>`) uzerinden bellek-ici buffer + guvenli opak yerel gorsel + inspector koprusu ile gercek tarayici iframe'i | Gercek tarayiciyla %100 uyum, Bootstrap/CDN/JS/goreli dosya calisir, IDE CSP'si bozulmaz, sifir yeni crate | Rust HTTP sunucu katmaninda HTML/CSS donusumu ve bellek katmani gerektirir | **Secildi** |
| **B: Sunucusuz `srcDoc` + Base64 Enjeksiyonu** | HTML'i `srcDoc` icine basip yerel resimleri base64 gomme ve ana CSP'yi gevsetme | Sunucu katmani gerektirmez | Ana IDE CSP'si zayiflar, goreli CSS/JS kirilir, buyuk resimlerde her tusta kasma | Elendi |
| **C: A + HTML'i `ui.schema.json` Tuvaline Parse Etme** | Yapistirilan HTML etiketlerini mutlak konumlu surukle-birak dugumlerine cevirme | Surukle-birak hissi | Bootstrap grid/flex duzeni ile sabit koordinat (`left/top`) catisir, duzeni bozar | Elendi |

---

## 5. Mimari Tasarim

### 5.1. Yukseltilmis `LocalWebPreviewServer` (`src-tauri/src/web_preview.rs`)

Mevcut sunucu halihazirda `127.0.0.1:0` uzerinde dinliyor, `O_NOFOLLOW` kullaniyor ve hassas yol segmentlerini engelliyor. Asagidaki yeteneklerle genisletilir:

1. **Oturum Anahtari ve Opak Harici Gorsel Tanimlayicilari (Guvenlik Tercihimiz):**
   - Sunucu baslatildiginda 128-bit rastgele bir `session_token` uretilir ve `WebPreviewLaunchResult` icinde `previewToken` olarak frontend'e donulur.
   - **Keyfi `?path=` parametresi ASLA acilmaz.** Bunun yerine sunucu bellek-ici bir `ext_img_handles: Arc<Mutex<HashMap<String, PathBuf>>>` tablosu tutar.
   - Yalnizca kullanicinin editordeki HTML/CSS kaynagi donusturulurken tespit edilip dogrulanan mutlak gorsel yollari bu tabloya rastgele 128-bit opak kimlikle (`/__blaze_ext_img/<opaque-id>`) kaydedilir (her HTML/CSS donusumu kendi gecerli setini yeniler).
   - Boylece on izleme iframe'i icinde calisan bir ucuncu taraf CDN veya kullanici betigi `location.search` okusa dahi `$HOME` icindeki baska hicbir gorseli tarayamaz veya sizdiramaz.
   - Ayrica tum on izleme HTML yanitlarinda `Referrer-Policy: no-referrer` basligi gonderilir; harici CDN isteklerine `previewToken` sizmaz.

2. **Bellek-Ici Kaydedilmemis Buffer Katmani (`overlay_files`):**
   - `Arc<Mutex<HashMap<String, Vec<u8>>>>` haritasi, calisma alanina goreli POSIX yollari (`src/index.html`, `styles/solar-theme.css`, `src/app.js`) anahtar olarak tutar.
   - Gelen bir HTTP isteginde once `overlay_files` kontrol edilir; eslesme varsa disk yerine bellekten aninda servis edilir, yoksa diskten `read_regular_file_nofollow` ile okunur.
   - Yeni Tauri IPC komutu:
     - `studio_sync_preview_buffers(workspace_root: String, files: HashMap<String, String>) -> StudioResult<()>`
     - Workspace degistiginde `overlay_files` ve `ext_img_handles` temizlenir.

3. **Genisletilmis MIME Tablosu:**
   - Mevcut MIME listesine `gif`, `avif`, `bmp`, `woff`, `woff2`, `ttf`, `otf`, `mp3`, `mp4`, `webm`, `map` eklenir.

4. **On Izleme HTML ve CSS Donusumu:**
   - **Harici tarayicida acilan saf URL'lerde** (`__blaze_preview=1` yokken) HTML/CSS hic degistirilmeden oldugu gibi servis edilir. (Not: proje disindaki ham `/home/...` yollari harici tarayicida acildiginda calismaz — bu bilinen ve kabul edilen bir sinirdir; kullanici tasinabilirlik icin `"Dosyalarda sec..."` ile projeye kopyalar.)
   - **IDE iframe'i tarafindan `?__blaze_preview=1&token=<tok>` ile istenen `.html`/`.htm` yanitlarinda:**
     1. **Satir Etiketleme (`data-blaze-line`):** `<script>`, `<style>`, `<!-- ... -->` ve `<!DOCTYPE>` bloklari atlanarak normal HTML acilis etiketlerine 1-tabanli kaynak satir numarasi eklenir (`data-blaze-line="20"`). Etikette zaten `data-blaze-line` varsa dokunulmaz.
     2. **Calisma Alani Oncelikli `/...` Gorsel Yolu Siniflandirmasi (Teknik Tercihimiz):**
        - HTML'deki `src="/..."` ve inline `style` / `<style>` icindeki `url("/...")` (ve workspace `.css` dosyalarindaki `url("/...")`) degerleri icin:
          - Once `overlay_files` ve `<workspace_root>/<rel>` kontrol edilir. Yol calisma alani icinde **varsa**, standart kok-goreli web yolu (`/assets/logo.png` gibi) olarak oldugu gibi birakilir.
          - Yol calisma alani icinde **yoksa** VE sistemde gecerli bir mutlak gorsel dosyasiysa (asagidaki guvenlik kurallarindan geciyorsa), `ext_img_handles` tablosuna eklenip `/__blaze_ext_img/<opaque-id>` olarak yeniden yazilir.
        - `http://`, `https://`, `data:`, `blob:` ve goreli (`../`, `./`) yollar hic degistirilmez.
     3. **Inspector & Konsol Kopru Betigi Enjeksiyonu:** `</body>` (yoksa dokuman sonu) oncesine kucuk bir inline `<script>` eklenir. Bu betik:
        - `console.log`, `console.warn`, `console.error`, `window.onerror`, `unhandledrejection` ve `<img>` yukleme hatalarini yakalayip `window.parent.postMessage({ type: 'blaze-live-console', token, level, message, line }, '*')` ile IDE'ye bildirir.
        - Parent'tan `{ type: 'blaze-inspect-mode', token, enabled }` mesajini dinler. Aktifken fare uzerindeki ogeyi cerceveler + `<tag.class> WxH` etiketi gosterir; tiklamada varsayilan link/form aksiyonunu engelleyip `{ type: 'blaze-inspect-select', token, line, tag, id, className, textPreview }` gonderir.
        - Yenileme oncesi/sonrasi kaydirma konumunu (`sessionStorage`) korur.
   - **Workspace `.css` dosyalarinda:** Ayni calisma-alani-oncelikli opak gorsel yolu donusumu (`url("/...")`) uygulanir (harici mutlak arka plan gorsellerinin CSS'te de gorunmesi icin).

5. **Guvenli Harici Gorsel Ucu (`/__blaze_ext_img/<opaque-id>`):**
   - Yalnizca `ext_img_handles` haritasinda kayitli opak kimlikler kabul edilir (kayitsiz her kimlik `404` / `403` doner; keyfi yol parametresi yoktur).
   - Kayit ve okuma aninda yol kontrolleri: mutlak dosya yolu olmali, `..` icermemeli, `has_blocked_web_segment` ve gizli nokta-dizin (`/.ssh`, `/.gnupg`, `/.config`, `/.local/share/keyrings`, `/.aws`, `/.kube`, `/.blaze-signing`) kontrollerinden gecmeli.
   - `symlink_metadata` ile sembolik bag reddedilir (`O_NOFOLLOW`), yalnizca normal dosya ve izinli gorsel uzantisi kabul edilir (`png`, `jpg`, `jpeg`, `gif`, `webp`, `svg`, `avif`, `bmp`, `ico`), maksimum boyut `25 MB` ile sinirlanir.
   - Yanit basliklarinda `Content-Security-Policy: sandbox` (ozellikle SVG icinde script calismasini engellemek icin) ve `X-Content-Type-Options: nosniff` donulur.

---

### 5.2. Tauri CSP ve Iframe Guvenlik Modeli

- `src-tauri/tauri.conf.json`:
  - `frame-src 'self' data: blob: http://127.0.0.1:*;`
  - Diger tum CSP direktifleri degismez.
- `RightDesignerPane.tsx` icindeki gercek tarayici on izleme iframe'i:
  - `src={livePreviewUrl}` (`http://127.0.0.1:<port>/<entry>?__blaze_preview=1&token=<tok>&rev=<n>`)
  - `sandbox="allow-scripts allow-forms allow-modals allow-popups allow-same-origin"`
  - `http://127.0.0.1:<port>` origin'i Tauri ana pencere origin'inden (`tauri://localhost` veya dev modda `http://localhost:3000`) farkli oldugu icin iframe icindeki kullanici betikleri Tauri IPC'sine (`window.__TAURI_INTERNALS__`) veya ana pencere DOM'una erisemez.
  - Parent tarafindaki `message` dinleyicisi `e.origin === livePreviewOrigin`, `e.source === iframe.contentWindow` ve `e.data.token === previewToken` kontrollerinin ucunu birden dogrular.

---

### 5.3. Akilli On Izleme Paneli, Kayit Korumasi ve Ekran Duzeni (`RightDesignerPane.tsx` & `App.tsx`)

1. **Serbest HTML Kayit Korumasi (`App.tsx` — Teknik Tercihimiz):**
   - `handleCodeChangeAndSync` icindeki `hasVisualAnnotations` kosulu **`newContent.includes('@node')`** olarak duzeltilir (yalnizca dosya gercekten `@node` isaretcisi tasiyorsa `ui.schema.json` senkronizasyonu ve kod uretimi calisir).
   - Kullanici onceden dugum iceren bir projedeki `src/index.html` dosyasina serbest HTML/Bootstrap yapistirip `Ctrl+S` yaptiginda dosya oldugu gibi diske ve belleğe kaydedilir; `ui.schema.json` yapistirilan kodu asla ezmez ve cikti paneline tek satirlik bilgilendirme duser.

2. **Otomatik Mod Secimi ve `@node` Geriye Uyumlulugu:**
   - Aktif dosya `.html`/`.htm` ise ve iceriginde `@node` bulunmuyorsa (veya `project.document.nodes.length === 0`): **serbest Web HTML** olarak siniflandirilir.
   - Dosya ilk acildiginda veya serbest HTML yapistirildiginda (kullanici bu dosya icin elle `Tasarim`/`Blueprint` secmemisse) panel otomatik olarak **Canli On Izleme** moduna gecer ve `LocalWebPreviewServer` ile gercek tarayici on izlemesini acar.
   - Kullanici serbest HTML dosyasinda elle `Tasarim` sekmesine gecerse bos siyah kutu yerine bilgilendirici bir bos durum ve tek tik `"Canlı Ön İzlemeye Geç"` dugmesi gosterilir.
   - **Geriye Uyumluluk (Teknik Tercihimiz):** `@node` isaretli ve `project.document.nodes.length > 0` olan `html-css-ts` projelerinde `Tasarim`, `Blueprint` ve `Canli On Izleme` (`designerRenderFrameworkPreview` + `onTriggerLiveEvent` canli olay loglari) mevcut haliyle calismaya devam eder; GTK4/Qt/WinForms projeleri de ayni sekilde korunur.

3. **Canli On Izleme Tam Alan Duzeni (Kullanici Tarafindan Onaylandi):**
   - Gercek tarayici **Canli On Izleme** modu aktifken, en sagdaki WinForms **Arac Kutusu (Toolbox) + Ozellikler (Properties)** paneli gizlenir.
   - `Serbest` cihaz modunda sahte pencere baslik cubugu ve `408x396` kutu siniri kaldirilir; iframe sag panelin **%100 genislik ve yuksekligini** gercek bir tarayici gibi kaplar.
   - `Tasarim` veya `Blueprint` sekmelerine gecildiginde Toolbox + Properties paneli ve tasarim tuvali aninda geri gelir.

4. **Gelismis On Izleme Ust Cubugu ve Konsol (Canli Web Modunda):**
   - **Cihaz Boyutu Secici:** `Serbest (%100)`, `Masaustu (1280x800)`, `Tablet (768x1024)`, `Mobil (390x844)`. Sabit cihaz secildiginde pencere ortalanir ve panele sigacak sekilde olceklenir.
   - **Ogeyi Incele (`Inspect`):** Ac/kapat dugmesi. Aktifken iframe icindeki herhangi bir ogeye tiklandiginda `onJumpToSourceLine(activeHtmlPath, line)` cagrilir ve Monaco ilgili satiri vurgular.
   - **Yenile & Harici Tarayicida Ac:** Manuel yenileme + tek tikla sistem tarayicisinda saf URL acma dugmesi.
   - **Canli Yenileme (Debounced ~250ms):** Proje icindeki `.html`, `.htm`, `.css`, `.js` dosyalarinda yapilan degisiklikler 250ms debounce ile `studio_sync_preview_buffers` uzerinden sunucuya gonderilir ve iframe `rev` parametresi artirilarak yenilenir.
   - **Daraltilabilir On Izleme Konsolu:** Panelin altinda ince bir cubuk (`Konsol (0)` / hata varsa kirmizi sayac). Acildiginda `log`, `warn`, `error` ve kirik `<img>` olaylarini zaman damgasi ve tiklanabilir satir numarasiyla listeler; `Temizle` dugmesi bulunur.

5. **Disk Calisma Alani Yoksa / Bagimsiz Dosya Fallback'i (Teknik Tercihimiz):**
   - Diskte acik bir calisma alani yoksa (`!project.diskRootPath`, orn. bellek-ici gecici oturum) veya `Ctrl+O` ile workspace disindan tek basina acilmis bir `.html` dosyasi duzenleniyorsa, canli on izleme zarifce `iframe srcDoc` (aktif HTML icerigiyle) fallback'ine duser.

---

### 5.4. `img src=` ve Varlik Secici ("Dosyalarda sec...") (`MonacoCodeEditor.tsx` & `src-tauri/src/ipc.rs`)

1. **Tetikleme Baglamlari:**
   - Dil destegi: `html`, `javascript`, `typescript` (JSX/TSX), `css`, `scss`.
   - Baglam algilayici (`detectAssetCompletionContext(linePrefix)`):
     - HTML/JSX: `<img ... src="`, `<source ... src="`, `<video ... poster="`, `<link ... href="`, `<a ... href="`, `<script ... src="` (hem tek tirnak, hem cift tirnak, hem de kullanici henuz `src=` yazip tirnak acmamisken).
     - CSS: `url(`, `url("`, `url('`.
   - Trigger karakterleri: `=`, `"`, `'`, `/`, `(`, `.`.

2. **Monaco Tamamlama Listesi ve Komut Akisi:**
   - Baglam eslestiginde (ve disk calisma alani aciksa) onerilerin en ustune (`sortText: "0000"`) su oge eklenir:
     - **Etiket:** `Dosyalarda seç...`
     - **Detay:** `Klasörlerden görsel/dosya seç ve yolu otomatik tamamla`
     - **Tur:** `CompletionItemKind.Folder`
     - **Insert & Komut:** Kullanici henuz tirnak acmadiysa `""` yerlestirip imleci tirnak icine alir; secim aninda kayitli Monaco komutu `universe.pickAssetFile` tetiklenir.
   - Hemen altinda (`sortText: "0001..."`) calisma alanindaki mevcut gorsel/medya/stil dosyalari aktif dosyanin klasorune gore hesaplanmis goreli yollarla listelenir (ornegin `src/index.html` icindeyken `../assets/images/logo.png`).
   - Disk calisma alani yoksa `"Dosyalarda seç..."` gizlenir (yalnizca bellek-ici proje dosyalari onerilir).

3. **Tauri Native Dosya Secme ve Projeye Aktarma IPC'si (`studio_pick_and_import_asset`):**
   - Imza:
     ```rust
     studio_pick_and_import_asset(
       workspace_root: String,
       active_file_rel_path: String,
       asset_kind: String, // "image" | "media" | "any"
     ) -> StudioResult<Option<PickedAssetResult>>
     ```
   - Donus yapisi:
     ```ts
     interface PickedAssetResult {
       relativePath: string;     // Orn: "../assets/images/resim.png"
       workspaceRelPath: string; // Orn: "assets/images/resim.png"
       copiedIntoProject: boolean;
       fileName: string;
     }
     ```
   - Davranis kurallari:
     1. `tauri-plugin-dialog` ile yerel dosya seciciyi `asset_kind` filtresiyle acar (`image` icin `png, jpg, jpeg, gif, webp, svg, avif, bmp, ico` + tum dosyalar; `media` icin `mp4, webm, mp3, wav, ogg` + gorseller + tum dosyalar).
     2. Kullanici iptal ederse `Ok(None)` doner, editordeki kod degismez.
     3. Secilen dosya dogrulanir: `symlink_metadata` ile sembolik bag reddedilir, `has_blocked_web_segment` / hassas dizin kontrolunden gecer, 25 MB siniri uygulanir.
     4. **Proje ici ise:** Dosya kopyalanmaz; `active_file_rel_path`'in bulundugu dizinden secilen dosyaya goreli POSIX yolu hesaplanir.
     5. **Proje disi ise (Tur Bazli Hedef Klasor — Teknik Tercihimiz):** Secilen dosyanin gercek uzantisina bakilarak gorselse `<workspace_root>/assets/images/`, video/ses ise `<workspace_root>/assets/media/`, diger dosyalarsa `<workspace_root>/assets/` dizinine kopyalanir. Dosya adindaki bosluklar ve Turkce/URL-sorunlu karakterler okunabilir guvenli ada normalize edilir (`Yapıştırılan resim.png` -> `yapistirilan-resim.png`; cakisma varsa `-2`, `-3` soneki eklenir). Ardindan aktif dosyaya gore goreli yol hesaplanir (`../assets/images/yapistirilan-resim.png`).
     6. Frontend donen `relativePath` degerini Monaco'daki hedef araliga (`src="<buraya>"`) yazar; `copiedIntoProject === true` ise proje dosya agacini (`Proje Mimarisi`) yeniler ve canli on izleme buffer'ini tetikler.

---

## 6. Gelistiriciye Birakilan Kararlar (Left to the Builder)

- HTML satir etiketleme (`data-blaze-line`) tarayicisinin ic veri yapisi (ancak `<script>`, `<style>`, yorum ve tirnakli attribute degerlerini bozmama kurali zorunludur).
- On izleme konsol panelinin kesin piksel yuksekligi ve ikon secimleri (`lucide-react` mevcut setinden).
- Cihaz boyutu secicide kullanilan olcekleme/zoom CSS kurallari.
- Dosya adi normalize edicinin karakter donusum ayrintilari.

---

## 7. Dogrulama ve Test Plani

1. **Rust Birim Testleri (`src-tauri`):**
   - `web_preview.rs`: bellek-ici `overlay_files` onceligi; `data-blaze-line` enjeksiyonunun `<script>`/`<style>` icerigini bozmamasi; calisma-alani-oncelikli `/...` siniflandirmasi (`/assets/logo.png` calisma alaninda varsa oldugu gibi kalmasi, yoksa ve gecerli host gorseliyse `/__blaze_ext_img/<opaque-id>` olarak yeniden yazilmasi); CSS `url("/...")` yeniden yazimi; `Referrer-Policy: no-referrer` basligi; `/__blaze_ext_img/<id>` ucunun kayitsiz kimlik / sembolik bag / `.ssh` / gorsel olmayan dosya (`.txt`, `.rs`) isteklerini reddetmesi.
   - `ipc.rs`: `studio_pick_and_import_asset` yol hesaplama, proje-ici vs proje-disi tur bazli klasorleme (`assets/images/`, `assets/media/`, `assets/`), isim cakismasi (`-2`) ve guvenli goreli yol uretimi testleri.
   - `crates/universe-designer`: mevcut `preview_inline_scripts_are_identical_and_match_tauri_csp_sha256` testinin yesil kalmasi.
2. **Frontend Birim Testleri (Vitest):**
   - `detectAssetCompletionContext` icin HTML (`src="`, `src=`, `href='`), JSX ve CSS (`url(`) testleri.
   - Serbest HTML otomatik on izleme secimi, kayit aninda ham HTML korumasi ve `@node` projelerinin geriye uyumluluk testleri.
3. **Canli Uygulama Dogrulamasi:**
   - Ekran goruntusundeki Bootstrap 4.6.2 + yerel `<img>` + `.ornek-resim` HTML kodunun yapistirildiginda tam alan gercek tarayici on izlemesinde sari/koyu kartlar ve yuvarlatilmis/daire gorsellerle birebir gorunmesi ve `Ctrl+S` sonrasi ezilmemesi.
   - `<img src=` yazildiginda `"Dosyalarda seç..."` ogesinin cikmasi, gorsel secildiginde `assets/images/` altina kopyalanip goreli yolun koda yazilmasi ve on izlemede aninda belirmesi.
   - `Ogeyi Incele` ile bir ogeye tiklayinca Monaco'nun dogru satira gitmesi.
