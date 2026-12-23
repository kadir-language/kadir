# KADİR (`KADIR Programming Language`)

Türkçe konuşur gibi yazılan, arka planda gerçek yerel makine kodu üreten genel amaçlı programlama dili.

- Resmî tanım (EN): `KADIR Programming Language`
- Kaynak uzantısı: `.ak`
- Komut: `kadir`
- Sürüm: `0.1.0`
- Organizasyon / Depo: https://github.com/kadir-language · https://github.com/kadir-language/kadir
- Geliştirme dili: Rust (`1.100.1`, `edition = "2024"`)
- Arka uç: Cranelift (`0.139.0`) + kendi IR'ımız (`kadir-ir`) + Rust Runtime (`libkadir_runtime.a`)

## Durum
- **Aşama 0 (Tasarım):** ✅ Tamamlandı.
- **Aşama 1 (İlk native derleyici):** ✅ Tamamlandı (`de`, değişkenler, aritmetik, koşullar, ELF çıkışı).
- **Aşama 2 (Temel programlama özellikleri):** ✅ Tamamlandı (`kere`, `sürece`, `döngüden çık`, `sonrakine geç`, `artır/azalt`, metin içi `{ad}`, Türkçe ek çözümleme, iç içe bloklar).
- **Aşama 3 (Veri yapıları, girdi ve işler):** ✅ Tamamlandı (RC+COW listeler, ekleme-sıralı sözlükler, iç içe yapılar, `sor`, işler/parametreler/özyineleme/monomorphization, bellek sızıntısı denetimi).
- **Aşama 4 (Hata yakalama, dosyalar, metin, tarih/saat, REPL ve proje araçları):** ✅ Tamamlandı (4A–4F uygulandı, test edildi ve native ELF olarak doğrulandı).
- **Aşama 5 (Web, ağ, veritabanı ve WebAssembly):** ✅ Tamamlandı (5A–5G: Tokio asenkron runtime, JSON, Reqwest HTTPS istemcisi, Axum HTTP sunucusu, WebSocket, SQLx SQLite ve WebAssembly + JS köprüsü).
- **Aşama 6 (Masaüstü, mobil, yaşam döngüsü ve çapraz hedefler):** ✅ Tamamlandı (6A–6G: 5 hedef nesne üretimi, `egui`/`eframe` C ABI GUI, yaşam döngüsü olayları, Android/iOS kabuk şablonları ve `kadir paketle`; platform SDK kısıtlamaları [PLATFORM-TARGETS.md](docs/PLATFORM-TARGETS.md) içinde belgeli).
- **Aşama 7 (Oyun geliştirme altyapısı):** ✅ Tamamlandı (7A–7G: Game Runtime, 2D grafik/sprite, `geçen_süre` tabanlı oyun döngüsü, gerçek pencere + headless doğrulama, klavye/fare girişi, AABB/daire çarpışma, ses ve oynanabilir ilk 2D oyun `examples/oyun_ilk.ak`; `raylib` prototip ve Godot GDExtension canlı editör doğrulaması bekliyor).
- **Aşama 8 (Kullanıcı tanımlı türler, kayıtlar ve modüller):** ✅ Tamamlandı (8A–8G: `tür tanımla`, kayıt oluşturma, Türkçe iyelik/hâl eki çözümleme, iç içe kayıtlar ve RC+COW, yapısal eşitlik, `kütüphanesini kullan.` / `dışarıya aç.`, çok dosyalı derleme, döngü/güvenlik/çakışma denetimi ve native ELF doğrulama).
- **Aşama 9 (Paket yöneticisi ve harici kütüphaneler):** ✅ Tamamlandı (9A–9G: `kadir.toml` / `kadir.lock`, deterministik SemVer 2.0 çözücü, güvenli `.tar.gz` önbellek + `kadir-tree-v1`, HTTPS + `Ed25519` imzalı indeks ve replay koruması, TOCTOU-güvenli paket modülü yükleme, çökme kurtarmalı işlem günlüğü ve `kadir paket` CLI iş akışları; çevrimiçi akışlar yerel TLS 1.3 test deposuyla doğrulandı).
- **Aşama 10 (Genel stabilizasyon, güvenlik denetimi ve 0.1.0 hazırlığı):** ✅ Tamamlandı (`0.1.0` Linux x86-64 sürümü onaylandı).

## Paket Yöneticisi (`kadir paket`)
- `kadir paket ekle <paket> [@sürüm] [--onayla]` — İmzalı indeksten paketi çözer, güvenlik uyarısı sonrası onay alır ve kurar.
- `kadir paket kur [--cevrimdisi]` — `kadir.lock` (yoksa `kadir.toml`) üzerinden paketleri doğrular/kurar; `--cevrimdisi` ağa çıkmaz.
- `kadir paket kaldır <paket>` — Doğrudan bağımlılığı kaldırır, grafiği günceller.
- `kadir paket güncelle [paket]` — Aralıklar içinde uyumlu yeni sürümleri günceller.
- `kadir paket listele` — Doğrudan ve geçişli bağımlılık ağacını çevrimdışı gösterir.
- `kadir paket bilgi <paket> [--agdan]` — Paket metadata, özet ve önbellek durumunu gösterir.
- `kadir paket denetle [--agdan]` — Manifest, kilit, imza, replay, `agac_sha256` ve modül bütünlüğünü denetler.
- `kadir paket temizle [--yas <gün>] [--tumu] [--onayla]` — Varsayılan olarak yalnızca bozuk/yarım kalmış geçici önbellek girdilerini temizler; doğrulanmış paketleri diğer projeleri korumak için silmez.

> **Önemli Not (Üretim Deposu):** Gerçek üretim paketi deposu (`paket.kadir-lang.org`) ve üretim `Ed25519` güven kökü henüz bulunmamaktadır. Bu nedenle varsayılan üretim güven kökü boş ve kapalı (`fail-closed`) tutulur; çevrimiçi paket akışları yerel TLS 1.3 test deposuyla doğrulanmıştır.

## Platform Desteği (0.1.0 Hedefi)
- **Resmî doğrulanan hedef:** Linux x86-64 (gerçek ELF çalıştırılabilir üretimi, çalıştırma ve `KADIR_LEAK_CHECK=1` bellek doğrulaması).
- **Deneysel / yalnızca nesne dosyası ve şablon üretimi:** Windows (`COFF`), macOS (`Mach-O`), Android (`ARM64` nesne + proje şablonu), iOS (`ARM64` nesne + Xcode şablonu) ve WebAssembly. Bu hedeflerde gerçek uygulama paketleme veya cihaz üstü çalıştırma henüz doğrulanmamıştır.
- **0.1.0 kapsam dışı:** Paket yayımlama hizmeti, canlı üretim paket deposu/anahtarı, çoklu/özel depo, Git/URL bağımlılıkları, native C/Rust FFI paketleri, dinamik kod yükleme, çalışma zamanı sandbox'ı, aynı paketin farklı ana sürümlerinin yan yana yüklenmesi, Wasm kayıt desteği, canlı Godot editörü doğrulaması, `raylib` sistem bağlantısı ve tam Android APK / iOS IPA paketlemesi.

## Kurulum ve Kullanım
```bash
cargo build --workspace --release
./target/release/kadir --sürüm
./target/release/kadir yeni konsol merhaba_proje
./target/release/kadir derle examples/test.ak -o test
./test
```

## Proje Yapısı
- `crates/kadir-diagnostics` — Konum (`Span`), `SourceMap` ve Türkçe hata raporlama
- `crates/kadir-morphology` — Türkçe büyük/küçük harf, NFC, ek çözümleme ve ünlü/ünsüz uyumu
- `crates/kadir-syntax` — Elle yazılmış lexer, AST ve ayrıştırıcı
- `crates/kadir-sema` — Ek çözümleme, kapsam/gölgeleme denetimi ve tip çıkarımı
- `crates/kadir-ir` — Hedefe bağımsız, tipli ara temsil (KADİR IR) ve doğrulayıcı
- `crates/kadir-codegen` — `Backend` trait'i ve Cranelift arka ucu
- `crates/kadir-runtime` — C ABI (`#[unsafe(no_mangle)]`) çalışma zamanı kitaplığı (`libkadir_runtime.a`)
- `crates/kadir-cli` — `kadir` komut satırı derleyicisi (`kadir` REPL, `derle`, `çalıştır`, `denetle`, `ir`, `asm`, `yeni`, `paket`, `paketle`, `test`, `biçimle`, `bilgi`)
- `examples/` — Örnek `.ak` programları
- `docs/` — Dil kılavuzu, gramer ve mimari belgeler

## Tasarım Belgeleri
| Belge | İçerik |
|---|---|
| [docs/VISION.md](docs/VISION.md) | Vizyon, felsefe, kapsam dışı olanlar |
| [docs/LANGUAGE-GUIDE.md](docs/LANGUAGE-GUIDE.md) | Dil Kılavuzu 0.1 |
| [docs/GRAMMAR.md](docs/GRAMMAR.md) | Sözcük ve cümle kalıbı grameri, ayrılmış sözcükler |
| [docs/TURKISH-MORPHOLOGY.md](docs/TURKISH-MORPHOLOGY.md) | Türkçe ek sistemi, büyük/küçük harf, ses olayları |
| [docs/TYPE-SYSTEM.md](docs/TYPE-SYSTEM.md) | Tip sistemi ve kapsam kuralları |
| [docs/MEMORY-MODEL.md](docs/MEMORY-MODEL.md) | Bellek modeli |
| [docs/COMPILER-ARCHITECTURE.md](docs/COMPILER-ARCHITECTURE.md) | Derleyici mimarisi, crate yapısı, IR |
| [docs/RUNTIME.md](docs/RUNTIME.md) | Runtime ve C ABI |
| [docs/BACKEND-COMPARISON.md](docs/BACKEND-COMPARISON.md) | LLVM / Cranelift / Wasm karşılaştırması |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Yol haritası ve kabul ölçütleri |
| [docs/DECISIONS.md](docs/DECISIONS.md) | Teknik karar kayıtları |

## Bilinen Sınırlamalar ve Güvenlik Notları (0.1.0-aday)
- **Bağımlılık Denetimi (`cargo audit`):** `libsqlite3-sys 0.40.0` (gömülü SQLite `3.54.1`) ile `RUSTSEC-2026-0459` / `CVE-2026-119375` kapatılmıştır ve bilinen güvenlik açığı (`vulnerabilities`) sayısı `0`'dır. Kalan 2 `unmaintained` uyarısı (`paste 1.0.15` — `RUSTSEC-2024-0436` ve `ttf-parser 0.25.1` — `RUSTSEC-2026-0192`) düzeltilmiş üst sürümü bulunmayan geçişli bağımlılıklardır ve Linux hedefindeki aktif bağımlılık ağacında yer almamaktadır.
- **SQL Güvenlik Sınırı:** `kadir_db_calistir` ve `kadir_db_sorgula` genel amaçlı SQL çalıştırma arayüzleridir. `sqlx::AssertSqlSafe` SQL enjeksiyonuna karşı otomatik temizlik yapmaz; kullanıcı verileri mutlaka `?` yer tutucuları ve `parametreleriyle` üzerinden bağlanmalıdır.
- **Platform Kapsamı:** Linux x86-64 native ELF üretimi ve yürütmesi doğrulanmıştır; Windows, macOS, Android ve iOS hedefleri deneyseldir.
