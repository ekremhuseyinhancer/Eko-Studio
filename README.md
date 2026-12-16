# Eko Studio

Hafif, günlük kullanıma yönelik görsel düzenleyici. İki biçimde çalışır:

- **Masaüstü** (Windows, macOS, Linux): Tauri v2 uygulaması.
- **Web**: aynı Rust motoru WebAssembly'e derlenir ve tarayıcıda çalışır; GitHub Pages'ten kurulumsuz açılır. Dosyalar hiçbir sunucuya yüklenmez.

Görüntü işleme, dosya biçimleri ve dışa aktarma Rust'ta (`eko-core`); arayüz Vue 3 + TypeScript ve iki sürümde aynıdır.

## Mimari

```
crates/eko-core/   Tüm görüntü mantığı (Tauri'den bağımsız, test edilebilir)
  doc.rs           Belge modeli: piksel / yazı / şekil / grup katmanları, maskeler
  raster.rs        256×256 karolu, paylaşımlı (copy-on-write) piksel deposu + mipmap
  render.rs        Tek render motoru: ekran önizlemesi ve dışa aktarma aynı kodu kullanır
  blend.rs         Normal, Çarp, Ekran, Kaplama, Koyulaştır, Açıklaştır, Yumuşak ışık, Fark
  history.rs       Geri al / yinele (belge anlık görüntüleri, karolar paylaşılır; tüm belge kopyalanmaz)
  ops.rs           Kırpma, yeniden boyutlandırma, tuval, döndürme, hizalama, maske, gruplama…
  selection.rs     Dikdörtgen, elips, kement, sihirli değnek, ekle/çıkar/kesişim, yumuşatma
  paint.rs         Fırça / silgi (vuruş başına tek geri alma adımı, seçimle sınırlı)
  text.rs          cosmic-text ile yazı (Noto Sans gömülü; Türkçe karakter, eksik font uyarısı)
  shape.rs         tiny-skia ile şekiller (dikdörtgen, yuvarlak köşe, daire, elips, üçgen, çizgi, ok, gölge)
  adjust.rs        Parlaklık/kontrast, doygunluk/sıcaklık, siyah-beyaz, bulanıklık, keskinleştirme
  import.rs        PNG/JPEG/WebP/GIF/BMP/TIFF okuma, EXIF yönü, ICC → sRGB, bellek sınırları
  export.rs        Normal kaydet (PNG/JPEG/WebP), çıktı boyutu (kırparak doldur / sığdır + boşluk)
  compress.rs      Sıkıştırarak kaydet: kalite modu, hedef dosya boyutu, PNG optimizasyonu
  project.rs       .ekostudio proje formatı (ZIP + manifest.json + gömülü PNG varlıklar + SHA-256)
  session.rs       Arayüzün kullandığı oturum API'si
crates/eko-core/tests/acceptance.rs   Kabul testleri
crates/eko-web/     Web motoru: eko-core'u WebAssembly'e bağlar; masaüstü komutlarıyla aynı adlar
src-tauri/          İnce Tauri komut katmanı, uzun işler arka planda, ilerleme + iptal
src/                Vue 3 + TS arayüz (tüm piksel işleri Rust'ta; arayüz yalnızca çizer)
  platform/         Masaüstü (Tauri IPC) / web (Web Worker) taşıyıcı, web dosya ve kurtarma işlemleri
  web/              Web Worker'lar: belge motoru ve ayrı (iptal edilebilir) sıkıştırma worker'ı
e2e/run_e2e.py      Masaüstü uygulamasında uçtan uca test (tauri-driver)
e2e/run_web_e2e.mjs Web sürümünde uçtan uca test (gerçek Chrome, puppeteer-core)
.github/workflows/ci.yml     Lint + testler + iki uçtan uca test, Windows/macOS/Linux paketleri
.github/workflows/pages.yml  Web sürümünü derler, test eder, GitHub Pages'e yayınlar
```

## Kurulum

Gerekenler: Rust (stable, 1.80+), Node.js 20+ (22 önerilir), npm.

**Windows 10/11:** Microsoft C++ Build Tools ("Desktop development with C++"), WebView2 (Windows 11'de hazır). Visual Studio 2026 C derleyicisi için gereken `/std:c11` ayarı `.cargo/config.toml` içinde.
**macOS 11+:** `xcode-select --install`.
**Linux (Ubuntu/Debian, geliştirme ve paketleme için):**
`sudo apt install libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev libayatana-appindicator3-dev libxdo-dev build-essential`

Kayıplı WebP kodlayıcı (libwebp) derlenirken bir C derleyicisi gerekir; yukarıdaki araçlar bunu sağlar.

```bash
npm ci
```

## Geliştirme komutları

| Komut | Ne yapar |
|---|---|
| `npx tauri dev` | Uygulamayı geliştirme modunda açar (Vite + Rust, sıcak yenileme) |
| `npm run typecheck` | vue-tsc tip denetimi |
| `npm test` | Arayüz birim testleri (vitest) |
| `cargo fmt --all -- --check` | Rust biçim denetimi |
| `cargo clippy --workspace --all-targets -- -D warnings` | Rust lint |
| `EKO_NO_SYSTEM_FONTS=1 cargo test --workspace --release` | Çekirdek + kabul testleri |
| `xvfb-run -a python3 e2e/run_e2e.py target/debug/eko-studio` | Uçtan uca GUI testi (Linux; `cargo install tauri-driver`, `webkit2gtk-driver`, `python3-pil` gerekir, önce `npx tauri build --debug --no-bundle`) |

## Web sürümü

Ek gereksinim: `rustup target add wasm32-unknown-unknown` ve `cargo install wasm-bindgen-cli --version 0.2.130 --locked` (sürüm `crates/eko-web/Cargo.toml` ile aynı olmalı).

| Komut | Ne yapar |
|---|---|
| `npm run dev:web` | Rust motorunu wasm'a derler, tarayıcıda geliştirme sunucusu açar (http://localhost:1420) |
| `npm run build:web` | Yayın derlemesi: `dist-web/` (göreli yollar; herhangi bir statik sunucuda veya alt klasörde çalışır) |
| `npm run preview:web` | `dist-web/`'i yerelde sunar (http://localhost:4173) |
| `npm run test:web-e2e` | Gerçek Chrome ile uçtan uca test (`CHROME_PATH` veya ilk argüman Chrome yolu) |

**GitHub Pages'te yayın:** Depoda *Settings › Pages › Source* için **GitHub Actions** seçin. `main` dalına her gönderimde `.github/workflows/pages.yml` web sürümünü derler, Chrome'da uçtan uca test eder ve `https://<kullanıcı>.github.io/<depo>/` adresine yayınlar. Not: GitHub Pages ücretsiz planda yalnızca **herkese açık** depolarda çalışır; özel depoda Pages için GitHub Pro/Team gerekir.

**Web ile masaüstü arasındaki farklar:**

| Konu | Masaüstü | Web |
|---|---|---|
| Dosya açma | Sistem penceresi, sürükle-bırak, "Birlikte aç" | Tarayıcı dosya seçici, sürükle-bırak |
| Kaydetme | Seçilen yola atomik yazma | Chrome/Edge: "Farklı kaydet" penceresi (Ctrl+S aynı dosyanın üzerine yazar). Firefox/Safari: indirme klasörüne indirir |
| Kurtarma kaydı | Uygulama veri klasörü | Bu tarayıcının IndexedDB deposu |
| Kayıplı WebP | libwebp (C) | Saf Rust `webp-lossy` (libwebp WebAssembly'e derlenemiyor); kalite ölçeği yakın ama aynı değil |
| PNG optimizasyonu | oxipng | En yüksek zlib düzeyi + uyarlamalı filtre (kayıpsız; oxipng kadar küçültmez) |
| Yazı tipleri | Sistem yazı tipleri + Noto Sans | Yalnızca gömülü Noto Sans (eksik font uyarısı gösterilir) |
| Azami görsel | 200 MP | ≈ 50 MP (WebAssembly 4 GB adres alanı) |
| Kısayollar | Hepsi | Tarayıcının ayırdıkları (Ctrl+N, Ctrl+W, Ctrl+T) menüden kullanılır |
| İlk açılış | — | ≈ 3,2 MB (gzip) motor indirilir, sonra tarayıcı önbelleğinden gelir |

Uzun işlemler (render, sıkıştırma) Web Worker'larda çalışır; arayüz donmaz. Sıkıştırma iptali, ayrı sıkıştırma worker'ı sonlandırılarak yapılır ve belge etkilenmez.

## Paketleme

| Platform | Komut | Çıktı |
|---|---|---|
| Windows x64 | `npx tauri build` | `target/release/bundle/nsis/*.exe`, `target/release/bundle/msi/*.msi` |
| macOS Apple Silicon | `rustup target add aarch64-apple-darwin && npx tauri build --target aarch64-apple-darwin` | `target/aarch64-apple-darwin/release/bundle/dmg/*.dmg` |
| macOS Intel | `rustup target add x86_64-apple-darwin && npx tauri build --target x86_64-apple-darwin` | `target/x86_64-apple-darwin/release/bundle/dmg/*.dmg` |
| Linux x64 / ARM64 | `npx tauri build --bundles deb,rpm,appimage` (AppImage için FUSE yoksa `APPIMAGE_EXTRACT_AND_RUN=1`) | `target/release/bundle/deb/*.deb`, `rpm/*.rpm`, `appimage/*.AppImage` |

İmzalama yapılandırılmadı: macOS'ta ilk açılışta Gatekeeper uyarısı (sağ tık → Aç), Windows'ta SmartScreen uyarısı çıkar.
Dağıtım için Apple Developer ID + notarization ve Windows kod imzalama sertifikası `tauri.conf.json` / CI gizli değişkenlerine eklenmelidir.
`.github/workflows/ci.yml` her push'ta Linux'ta lint + testleri + uçtan uca testi çalıştırır, ardından Windows, macOS (evrensel: ARM + Intel) ve Linux (x64 + ARM64; deb, rpm, AppImage) paketlerini üretip artefakt olarak yükler. Linux paketleri, eski glibc'li Ubuntu 22.04'te derlendiği için daha yeni dağıtımlarda da çalışır.

## Sürümleme ve güncelleme

**Sürüm numarası tek yerden gelir: `package.json`.** `tauri.conf.json` (`"version": "../package.json"`), MSIX paketi (`scripts/make-msix.ps1`, `a.b.c.0`), Hakkında penceresi ve site oradan okur; `Cargo.toml` / `Cargo.lock` betikle eşitlenir. CI, `npm run surum:kontrol` ile hepsinin aynı olduğunu ve yama notunun yazıldığını denetler.

Yeni sürüm çıkarmak:

1. `npm run surum -- 0.3.0` → sürümü her yerde değiştirir, `docs/release-notes.json` başına bir kayıt ekler.
2. Kayıttaki `TODO` yerlerine Türkçe notları yazın, `npm run surum:kontrol`, commit, `main`'e birleştirin.
3. `git tag v0.3.0 && git push origin v0.3.0` (ya da GitHub'da `v0.3.0` etiketli bir sürüm yayınlayın).
4. `.github/workflows/release.yml` taslak sürüm açar; Windows (EXE, MSI, Store için MSIX), macOS (Apple Silicon + Intel tek evrensel DMG) ve Linux (x64 + ARM64; deb, rpm, AppImage) paketlerini, imzalarını (`.sig`) ve `latest.json`'u yükler.
5. GitHub'da taslağı **Publish release** ile yayınlayın. Kurulu uygulamalar bir sonraki açılışta yeni sürümü görür.

**Uygulama içi güncelleme:** Masaüstü uygulaması açılışta `releases/latest/download/latest.json` adresine bakar. Yeni sürüm varsa üst çubukta **Güncelleme var** çıkar; basınca yama notları (`release-notes.json`, sitedeki *Yama notları* sayfasıyla aynı) gösterilir. Kullanıcı **Güncelle**'ye basmadan hiçbir şey indirilmez. Paketler, `tauri.conf.json`'daki açık anahtarla doğrulanır; imzalamak için depoda `TAURI_SIGNING_PRIVATE_KEY` secret'ı gerekir (anahtar şifresizse `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` gerekmez). Microsoft Store (MSIX) kurulumunda düğme görünmez ve güncelleyici yüklenmez; Store günceller.

**Site:** `docs/` içindeki `indir.html` (GitHub API'den her zaman en son yayınlanmış sürümün dosyaları), `yama-notlari.html` ve `release-notes.json`, `npm run build:web` ile web sürümünün yanına kopyalanır ve Pages'te yayınlanır.

### Linux'ta kurulum (son kullanıcı)

(Derleme çıktısındaki dosya adlarında boşluk vardır, ör. `Eko Studio_0.1.0_amd64.deb`; aşağıda teslim edilen adlar kullanıldı.)

| Dağıtım | Komut |
|---|---|
| Ubuntu / Debian / Mint | `sudo apt install ./eko-studio_0.1.0_amd64.deb` (WebKitGTK bağımlılıkları otomatik kurulur) |
| Fedora / openSUSE | `sudo dnf install ./eko-studio-0.1.0-1.x86_64.rpm` |
| Diğerleri | `chmod +x eko-studio_0.1.0_amd64.AppImage && ./eko-studio_0.1.0_amd64.AppImage` |

Kurulumdan sonra uygulama menüde *Grafik* altında görünür; `.ekostudio` dosyaları ve PNG/JPEG/WebP/GIF/BMP/TIFF görseller için "Birlikte aç" seçeneğine eklenir.

Gereken çalışma zamanı: WebKitGTK 4.1 (Ubuntu 22.04+, Debian 12+, Fedora 36+). Wayland ve X11 desteklenir.

## Kısa kullanım kılavuzu

**Başlarken.** *Dosya → Aç* (Ctrl+O) ile görsel veya `.ekostudio` projesi açın, ya da dosyayı pencereye sürükleyin veya dosya yöneticisinde çift tıklayın (Birlikte aç). Ctrl+V panodaki görseli yapıştırır. *Görsel ekle* yeni katman olarak ekler.

**Araçlar (sol çubuk).** Taşı V · Dikdörtgen seçim M · Elips seçim Shift+M · Kement L · Sihirli değnek W · Kırp C · Fırça B · Silgi E · Damlalık I · Yazı T · Şekil U · El H (veya Boşluk) · Yakınlaştır Z. Üstteki seçenek çubuğu seçili araca göre değişir (fırça boyutu/sertlik/opaklık, değnek toleransı ve bitişik seçeneği, kırpma oranı vb.).

**Cetvel ve kılavuzlar.** *Görünüm → Cetveller* (Ctrl+R) tuvalin üstünde ve solunda piksel cetvellerini açar/kapatır; cetveller yakınlaştırma ve kaydırmayla güncellenir, imleç konumu pembe, seçili katmanın kapladığı alan mavi şeritle gösterilir. Üst cetvelden aşağı sürükleyince yatay, sol cetvelden sağa sürükleyince dikey kılavuz eklenir (katman kenarlarına, ortaya ve seçime yapışır; Alt ile yapışmasız). Taşı aracıyla kılavuz sürüklenerek taşınır, tuvalin dışına bırakılınca silinir. *Görünüm → Kılavuzlar* menüsünde göster/gizle (Ctrl+;), kilitle, sayısal *Yeni kılavuz…* (px veya %), tuvalin ortasına kılavuz ve temizle bulunur. Katman taşırken kılavuzlara yapışılır. Kılavuzlar projeyle kaydedilir, geri alınabilir, kırpma/döndürme/boyutlandırmayla birlikte konum değiştirir ve dışa aktarılan görsele girmez.

**Katmanlar.** Sağ panelde seçme (Shift/Ctrl ile çoklu), çift tıkla ad değiştirme, sürükleyerek sıralama, göz (gizle) ve kilit, opaklık ve karışım modu. Alttaki düğmeler: yeni katman, grup, maske ekle, kırpma maskesi, çoğalt, yukarı/aşağı, sil.

**Maskeler.** Katman küçük resminin yanında maske küçük resmi görünür; hangisi düzenleniyorsa mavi çerçeveyle işaretlenir ve durum çubuğunda "Düzenlenen: maske/katman" yazar. *Özellikler → Katmanı düzenle / Maskeyi düzenle* ile geçiş yapılır. Maskede beyaz gösterir, siyah gizler, gri kısmen gösterir. Ters çevir, devre dışı bırak, kaldır ve *Seçimden maske* menüdedir.

**Kırpma ve boyut.** Kırp aracında serbest, sabit oran veya hedef piksel ölçüsü (ör. 900 × 600) seçin; çerçeveyi sürükleyip hangi alanın kalacağını belirleyin, Enter ile uygulayın. *Görüntü → Hedef ölçüye getir* tek adımda 1366×768 → 900×600 yapar: **Kırparak doldur** (sünmeden, taşan kısmı kırpar; konum seçilebilir) veya **Tamamını sığdır, boşluk ekle**. *Görsel boyutu* tüm görüntüyü ölçekler (oran kilidi), *Tuval boyutu* görüntüyü ölçeklemeden tuvali çapa noktasına göre büyütür/küçültür. Dışa aktarma boyutu ayrıca kayıt diyaloglarında seçilir ve belgeyi değiştirmez.

**Yazı ve şekiller.** Yazı aracıyla tuvale tıklayın; metin, font, boyut, renk, hizalama, satır aralığı, kalın/italik Özellikler panelinde düzenlenir. Seçilen font sistemde yoksa uyarı görünür ve Noto Sans kullanılır. Şekil aracıyla sürükleyerek çizin; dolgu, kontur, kalınlık, köşe yarıçapı ve gölge düzenlenebilir. Yazı ve şekiller projede düzenlenebilir olarak kalır; piksel boyamak için *Katman → Rasterleştir* gerekir.

**Ayarlamalar.** *Görüntü → Ayarlar* (Ctrl+M): canlı önizleme, Uygula veya İptal. İptal kaynağı değiştirmez; uygulanan ayar geri alınabilir.

**Üç ayrı kayıt.**
1. *Projeyi kaydet* (Ctrl+S): katmanlar, maskeler, yazı ve şekiller düzenlenebilir olarak `.ekostudio` dosyasına kaydedilir. Başlıktaki • ve durum çubuğu kaydedilmemiş değişiklikleri gösterir; kapatırken uyarı çıkar.
2. *Normal kaydet…* (Ctrl+Alt+E): düz PNG / JPEG / WebP. PNG ve WebP şeffaflığı korur; JPEG için arka plan rengi seçilir. Çıktı ölçüsü ve tahmini piksel boyutu gösterilir.
3. *Sıkıştırarak kaydet…* (Ctrl+Alt+S): kalite modu veya hedef dosya boyutu (ör. 258 KB). Orijinal ve sonuç boyutu, ölçüler ve azalma yüzdesi; yakınlaştırılabilir önce/sonra karşılaştırması. Kaydedilen dosya önizlenen baytlarla birebir aynıdır. Hedefe ulaşılamazsa açıkça söylenir ve format değişikliği veya sizin seçeceğiniz küçültme önerilir; çözünürlük izniniz olmadan düşürülmez. Birim: 1 KB = 1000 bayt, 1 MB = 1 000 000 bayt.

**Kurtarma.** Açık belge her 60 saniyede uygulama veri klasörüne (`kurtarma/`) otomatik yedeklenir; asıl proje dosyasının üzerine asla yazılmaz. Beklenmedik kapanmadan sonra açılışta kurtarma önerilir (*Dosya → Kurtarma kayıtları*). Dosyalar yalnızca sizin seçtiğiniz konumlara yazılır; hiçbir yere gönderilmez.

## Test sonuçları (bu ortamda: Ubuntu 24.04, x86_64, 11 Aralık 2026)

| Kontrol | Sonuç |
|---|---|
| `cargo fmt --check` | Temiz |
| `cargo clippy --workspace --all-targets -D warnings` | Uyarı yok |
| `cargo test --workspace --release` | 28 birim + 18 kabul + 2 web dağıtıcı testi geçti |
| `vue-tsc --noEmit` | Hata yok |
| `vitest run` | 11/11 geçti |
| `vite build`, `tauri build --bundles deb,rpm,appimage` | Başarılı (.deb 8,4 MiB, .rpm 8,5 MiB, AppImage 83 MiB) |
| `.deb` paketini `apt install` ile kurma | Kuruldu; menü kısayolu, simge ve `.ekostudio` MIME türü kaydı doğrulandı |
| `e2e/run_e2e.py` (gerçek uygulama, Xvfb + tauri-driver; debug derleme ve kurulu `.deb`) | 27/27 kontrol geçti |
| AppImage | Açıldı, komut satırından verilen projeyi yükledi (ekran görüntüsüyle kontrol) |
| `cargo clippy -p eko-core -p eko-web --target wasm32-unknown-unknown -D warnings` | Uyarı yok |
| `cargo test -p eko-web` (web komut dağıtıcısı) | 2/2 geçti |
| `npm run build:web` | Başarılı (wasm 8,6 MB, gzip 3,2 MB) |
| `e2e/run_web_e2e.mjs` (Chrome 159 headless, yerel sunucu) | 21/21 kontrol geçti |

Kabul testleri şunları doğrular: kılavuzların kaydedilip açılması, geri alınması ve kırpma/döndürmeyle konum değiştirmesi; 1366×768'den sünmeden tam 900×600 (kırparak doldur, sığdır, hedef ölçülü kırpma, kodlanmış dosya ölçüsü); katman/maske/yazı/şeklin kaydet-yeniden aç sonrası korunması ve düzenlenebilmesi; dışa aktarmada maske, opaklık ve karışım modlarının (Normal/Çarp/Ekran/Kaplama) doğru uygulanması, gri maske, kırpma maskesi; fırça, silgi, maske, kırpma ve ayarlamanın geri alınabilmesi; seçimin fırçayı sınırlaması; PNG/WebP şeffaflığı ve JPEG arka planı; ~5 MB'lık görselden ≤258 KB hedefe ulaşma ve ulaşılamayan hedefin dürüstçe raporlanması; önizleme baytlarının kaydedilen dosyayla aynı olması; sıkıştırmanın belgeyi değiştirmemesi; Türkçe yazı ve eksik font uyarısı.

## Bilinen sınırlamalar

- **Windows ve macOS gerçek cihazda henüz denenmedi.** GUI ve uçtan uca testler yalnızca Linux'ta çalıştı. GitHub Actions'ta (11 Aralık 2026) çekirdek testleri Windows x64, macOS Intel ve macOS Apple Silicon'da geçti; Windows (msi, nsis), macOS (dmg) ve Linux x64/ARM64 (deb, rpm, AppImage) paketleri başarıyla üretildi. Paketler imzasız ve bir kullanıcının bunları kurup açması henüz denenmedi.
- Bu ortamda Linux x64 `.deb`, `.rpm` ve AppImage üretildi. `.deb` Ubuntu 24.04'e kuruldu ve test edildi; `.rpm` Fedora'da, AppImage başka dağıtımlarda denenmedi. `.dmg`, `.msi`, `.exe` burada üretilmedi.
- **Web sürümü yalnızca headless Chrome'da test edildi.** Firefox, Safari ve mobil tarayıcılar denenmedi. GitHub Pages iş akışı hazır ama henüz bir depoda çalıştırılmadı.
- Web sürümünde kayıplı WebP saf Rust kodlayıcıyla yapılır; aynı kalite değerinde dosya boyutu ve görünüm masaüstündeki libwebp'den biraz farklı olabilir. PNG optimizasyonu masaüstündekinden daha az küçültür.
- Uygulama tek pencereli: zaten açıkken başka bir dosyayı "Birlikte aç" ile açmak (Windows/Linux) yeni bir pencere başlatır.
- Uygulama imzalanmamış (Gatekeeper/SmartScreen uyarısı).
- Ayarlamalar seçime değil tüm katmana uygulanır (seçimle sınırlamak için önce seçimi yeni katmana kopyalayın veya maske kullanın).
- Maske, oluşturulduğu andaki katman alanıyla sınırlıdır; katman sonradan büyütülürse dışarıda kalan kısım maskenin "dış değeri" ile davranır.
- Seçim değişiklikleri geri alma geçmişine dahil değil.
- Yazı belge çözünürlüğünde rasterleştirilir; çok büyük yakınlaştırmada hafif yumuşama görülebilir (dışa aktarma etkilenmez).
- Döndürülmüş katmanda oransız ölçekleme yaklaşık sonuç verir.
- Renk yönetimi: gömülü ICC profilleri açılışta sRGB'ye çevrilir, çıktı her zaman sRGB'dir; CMYK ve 16 bit derinlik desteklenmez (8 bit'e indirilir, uyarı verilir).
- Kapsam dışı: yapay zekâ ile nesne silme, üretken dolgu, RAW, PSD.

## Lisanslar

Gömülü Noto Sans fontları SIL Open Font License 1.1 altındadır (`crates/eko-core/assets/fonts/OFL.txt`).
