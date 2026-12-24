# Yol Haritası

Her aşama: **derle + birim + entegrasyon + native örnek + negatif test + rapor** ile kapanır. Hiçbir aşama bir öncekinin testlerini kırmadan kapanamaz.

## Aşama 0 — Tasarım (bu belge seti) ✔
## Aşama 1 — İlk native derleyici ✅ TAMAMLANDI
- Rust 1.100.1 (`rust-toolchain.toml`), 8 crate workspace, Cranelift 0.139.0 + `kadir-ir` + `kadir-runtime` (`libkadir_runtime.a`).
- Tamamlananlar: `de`, sayı/metin/mantık sabitleri, `olsun`/`artık … olsun`, aritmetik (`+ - * / // %`), karşılaştırmalar, `öyleyse/yoksa/değilse/tamamdır.`, `ve/veya/değil`, Türkçe soru eki uyumu, Türkçe hata raporlama, 43 test ve doğrulanmış Linux x86-64 ELF çıktısı (`examples/merhaba.ak`, `examples/test.ak`, `examples/temel.ak`).

## Aşama 2 — Koşullar, döngüler ve temel programlama ✅ TAMAMLANDI
**Kapsam (liste, sözlük, fonksiyon, dosya bu aşamada YOK):**
- Belirli sayıda tekrar (`N kere şunu yap:` … `tamamdır.`, `0` = çalışmaz, negatif = çalışma zamanı hatası).
- Koşullu tekrar (`KOŞUL olduğu/olmadığı sürece şunu yap:` … `tamamdır.`).
- Döngü kontrolü (`döngüden çık.`, `sonrakine geç.`, en içteki döngüye uygulanır).
- Artırma ve azaltma (`sayıyı 1 artır.`, `bakiye 100 azalt.`, miktarsızsa derleme zamanı hatası).
- Metin içi değer yerleştirme (`"Merhaba {isim}, yaşın {yaş}." de.`, `\{` kaçışı, iç içe `{` hatası, tanımsız değişkende Türkçe hata).
- İç içe koşul ve döngüler.
- Değişken adlarına gelen Türkçe eklerin kapsam ve tür bilgisiyle çözülmesi (`listeye/listeyi/listede/listeden/listenin`, ünsüz yumuşaması istisnaları, belirsizlikte hata).

## Aşama 3 — Veri yapıları, işler ve kullanıcı girdisi ✅ TAMAMLANDI
- **3A:** RC + COW bellek modeli (`kadir_canli_nesne_sayisi` sayacı), listeler (`boş liste`, `[...]`, `ekle`, `çıkar`, `sırala` Türkçe alfabe sırası, `boşalt`, `eleman sayısı`, `var mı?`, `2'nci elemanı`, `her birini ...`).
- **3B:** Sözlükler (`boş sözlük`, ekleme sırası korunur, `["anahtar"]`, `çıkar`, `var mı?`, `eleman sayısı`, `her birini K ve V olarak aklında tut:`), iç içe liste/sözlükler, sonsuz tür döngüsü engeli (`occurs check`).
- **3C:** Kullanıcı girdisi (`diye sor, cevabı ... olarak [...] aklında tut.`, UTF-8 doğrulama, ondalıkta hem `3,5` hem `3.5` kabulü, Türkçe sayı hata mesajları).
- **3D:** İşler (`AD diye bir iş oluştur:`, parametre bildirimi, `AD işini ... ile yap`, `sonucunu geri ver.`, `işten çık.`, izole kapsam, monomorphization, özyineleme).
- **3E:** Entegrasyon, `KADIR_LEAK_CHECK=1` sıfır sızıntı testleri ve ELF doğrulaması.

## Aşama 4 — Hata yakalama, dosyalar, metin, tarih/saat, REPL ve standart kütüphane ✅ TAMAMLANDI
- **4A (Uygulandı · Test edildi · Native doğrulandı):** Hata yakalama (`şunu dene: … bir hata çıkarsa, hatayı sorun olarak aklında tut: … tamamdır.`), iç içe bloklar, hata yayılımı ve hata yollarında RC temizliği; özyineleme derinliği sınırı (500) ve monomorphization üst sınırı (64).
- **4B (Uygulandı · Test edildi · Native doğrulandı):** Dosya ve klasör işlemleri (`dosya.rs`: UTF-8 okuma, güvenli atomik yazma, sonuna ekleme, silme, kopyalama, yeniden adlandırma, klasör oluştur/sil/listele).
- **4C (Uygulandı · Test edildi · Native doğrulandı):** Metin işleme (`metin.rs`: Türkçe I/İ büyük/küçük harf, `unicode-segmentation` 1.14.0 ile grafem kümesi uzunluğu, 1-tabanlı indeksleme ve dilimleme, `+` birleştirme, `içinde ... var mı?`, `ile başlıyor/bitiyor mu?`, değiştirme, bölme, kırpma).
- **4D (Uygulandı · Test edildi · Native doğrulandı):** Tarih ve saat (`zaman.rs`: sistem tarihi/saati, yerel zaman dilimi, monotonik süre `şimdiki süre`, tarih farkı ve gün/saat ekleme).
- **4E (Uygulandı · Test edildi · Native doğrulandı):** Etkileşimli mod (REPL: `kadir` — biriken oturum derlemesi ile değişken, tür ve iş kapsamı korunur).
- **4F (Uygulandı · Test edildi · Native doğrulandı):** Standart kütüphane modülleri (`dosya`, `metin`, `zaman`, `liste`, `sozluk`) ve proje araçları (`kadir.toml`, `kadir yeni`, `kadir test`, `kadir biçimle`).
## Aşama 5 — Web ve ağ ✅ TAMAMLANDI
- **5A (Uygulandı · Test edildi):** Tokio asenkron runtime (`async_rt.rs`), görev başına izole hata ve blocking I/O koruması ([ASYNC-CONCURRENCY.md](ASYNC-CONCURRENCY.md)).
- **5B (Uygulandı · Test edildi · Native doğrulandı):** Ayrı `Json` türü (`json.rs`), RC+COW, derinlik/boyut sınırı.
- **5C (Uygulandı · Test edildi · Native doğrulandı):** Reqwest HTTPS/HTTP istemcisi (`http_istemci.rs`, varsayılan TLS doğrulama açık, zaman aşımı, gövde sınırı).
- **5D (Uygulandı · Test edildi · Native doğrulandı):** Axum + Hyper HTTP sunucusu (`http_sunucu.rs`, kontrollü kapanma, gövde/eşzamanlılık/zaman aşımı sınırı).
- **5E (Uygulandı · Test edildi):** WebSocket (`ws.rs`, `tokio-tungstenite`, boyut sınırı, backpressure).
- **5F (Uygulandı · Test edildi · Native doğrulandı):** SQLite veritabanı (`db.rs`, `sqlx`, bağlantı havuzu, parametreli sorgular, işlemler/geri alma).
- **5G (Uygulandı · Test edildi · Wasm doğrulandı):** WebAssembly arka ucu (`wasm.rs`, `wasm-encoder` + `wasmparser` doğrulaması + JS/HTML köprüsü, `kadir derle --hedef wasm`).
## Aşama 6 — Masaüstü ve mobil ✅ TAMAMLANDI (Ortam Sınırları Belgeli)
- **6A (Tasarlandı · Nesne üretimi doğrulandı):** Linux x86-64 (ELF çalıştırma), Windows x86-64 (COFF `.obj`), macOS ARM64 (Mach-O `.o`), Android ARM64 (ELF64 `.o`), iOS ARM64 (Mach-O `.o`) — bkz. [PLATFORM-TARGETS.md](PLATFORM-TARGETS.md).
- **6B (Tasarlandı · Seçildi):** `egui`/`eframe` (MIT OR Apache-2.0, `gui` özellik bayrağı arkasında); `SDL3` Aşama 7 oyunlara ayrıldı — bkz. [GUI-COMPARISON.md](GUI-COMPARISON.md).
- **6C & 6F (Uygulandı · Test edildi · Native doğrulandı):** `bir masaüstü/mobil uygulaması oluştur:`, pencere/düğme/metin alanı/onay kutusu/mesaj kutusu, C ABI olay geri çağrıları ve yaşam döngüsü (`açıldığında`, `arka plana geçtiğinde`, `tekrar açıldığında`, `kapatıldığında`).
- **6D & 6E & 6G (Uygulandı · Şablon & nesne üretimi doğrulandı):** `kadir yeni masaustu/android/ios`, Android Gradle/Kotlin/Manifest kabuğu, iOS Swift/Xcode/Info.plist şablonu + `ios_dogrula.sh`, `kadir paketle`. (Ubuntu geliştirme ortamında NDK/Gradle ve macOS/Xcode kurulu olmadığından APK/IPA paketleme ve emülatör/cihaz testleri bu ortamda çalıştırılmadı.)
## Aşama 7 — Oyun ✅ TAMAMLANDI
- **7A (Tasarlandı · Araştırıldı):** `raylib 6.2`, `SDL3 3.4.22`, `Godot GDExtension`, `Bevy 0.20`, `Macroquad 0.4.16`, `wgpu` karşılaştırıldı ([GAME-ENGINE-RESEARCH.md](GAME-ENGINE-RESEARCH.md)).
- **7B–7F (Uygulandı · Test edildi · Gerçek pencere & headless native doğrulandı):** `kadir-runtime/src/game/` (`game`, `game-window` ve isteğe bağlı `game-raylib` özellik bayrakları; GUI'den bağımsız Game Runtime), `bir oyun oluştur:`, `oyun her karede:`, `geçen_süre` tabanlı hareket, 2D dikdörtgen/daire/metin/varlık çizimi, klavye girişi, AABB/daire çarpışma, ses olayları ve oynanabilir örnek [examples/oyun_ilk.ak](../examples/oyun_ilk.ak).
- **7G (Uygulandı · Birim test edildi · Canlı Godot doğrulaması bekliyor):** Godot 4 GDExtension resmî 3 parametreli C ABI köprüsü (`kadir_godot_baslat` in `godot.rs`, [GODOT-GDEXTENSION.md](GODOT-GDEXTENSION.md)), test projesi (`examples/godot_test/`) + doğrulama betiği (`scripts/godot_dogrula.sh`) ve `raylib 6.2` C ABI prototipi (`raylib_backend.rs`, `game-raylib`). (Canlı Godot 4 editörü ve `raylib-sys` için gerekli `cmake`/`pkg-config`/X11/GL C başlıkları bu ortamda kurulu değildir.)
## Aşama 8 — Kullanıcı Tanımlı Türler, Kayıtlar ve Modüller ✅ TAMAMLANDI
- **8A (Tasarlandı):** Kayıt ve modül dil tasarımı, Türkçe iyelik/hâl eki çözümleme ve RC+COW bellek kuralları ([STAGE8-RECORDS-AND-MODULES.md](STAGE8-RECORDS-AND-MODULES.md)).
- **8B–8D (Uygulandı · Test edildi · Native doğrulandı):** `kişi diye bir tür tanımla:`, `kadir diye bir kişi oluştur:`, `kadir'in adını de.`, `kadir'in yaşı artık 26 olsun.`, iç içe kayıtlar, sonsuz boyutlu tür döngüsü engeli, `KadirKayit` RC+COW değer semantiği, liste/sözlük/iş içinde kayıt ve yapısal eşitlik (`eşit mi?`).
- **8E–8G (Uygulandı · Test edildi · Linux x86-64 Native doğrulandı):** `kütüphanesini kullan.`, `işini/türünü dışarıya aç.`, nitelikli erişim (`kütüphanesindeki`), iç içe klasörler, döngüsel bağımlılık / ad çakışması / yol güvenliği (`..`, mutlak yol ve `canonicalize` ile sembolik bağlantı sınırı) denetimi ve çok dosyalı tek ELF üretimi ([examples/kayitlar.ak](../examples/kayitlar.ak), [examples/modul_proje/ana.ak](../examples/modul_proje/ana.ak)). (Not: Kayıtların WebAssembly arka ucu desteği ertelenmiştir; sembolik bağlantı çıkış testi Aşama 9 güvenlik testlerine dahil edilmiştir.)
## Aşama 9 — Paket Yöneticisi ve Harici Kütüphaneler ✅ TAMAMLANDI (9E canlı üretim deposu bekliyor)
- **9A (Tasarlandı — Onaylandı):** Tekil deterministik geri izlemeli SemVer çözümleyici, `.tar.gz` arşiv güvenliği, `Ed25519` imzalı merkezi indeks, `arsiv_sha256` + `agac_sha256` önbellek doğrulaması, `"paket" kütüphanesini takma_ad olarak kullan.` grameri ve güvenlik tehdit modeli ([STAGE9-PACKAGE-MANAGER-DESIGN.md](STAGE9-PACKAGE-MANAGER-DESIGN.md)).
- **9B (Uygulandı · Test edildi):** `kadir.toml` kütüphane manifesti ve deterministik `kadir.lock` ayrıştırıcısı/yazıcısı (`manifest.rs`, `kilit.rs`).
- **9C (Uygulandı · Test edildi):** SemVer 2.0 ve deterministik geri izlemeli bağımlılık çözücüsü (`cozucu.rs`).
- **9D (Uygulandı · Test edildi):** Güvenli POSIX USTAR `.tar.gz` arşiv açıcı, kanonik `kadir-tree-v1` `agac_sha256` ve atomik önbellek (`arsiv.rs`, `agac_ozeti.rs`, `onbellek.rs`).
- **9E (Uygulandı · Yerel TLS/Ed25519 test edildi · Canlı üretim deposu bekliyor):** HTTPS depo istemcisi, ham bayt `Ed25519` indeks imza doğrulaması ve replay koruması (`imza.rs`, `depo.rs`).
- **9F (Uygulandı · Test edildi · Linux x86-64 Native doğrulandı):** `"ornek-matematik" kütüphanesini mat olarak kullan.`, `"ornek-matematik/vektor" kütüphanesini vektor olarak kullan.` sözdizimi, tek geçişli TOCTOU-güvenli önbellek doğrulama + okuma (`agac_sha256_ve_kaynaklari_hesapla`, `onbellek_dogrula_ve_oku`), çevrimdışı `Ed25519` imzalı indeks çapraz doğrulaması, kapsam yalıtımı, doğrudan bağımlılık zorunluluğu ve ağa çıkmadan native ELF üretimi (`paket_yukleyici.rs`, `kadir-sema`, `asama9f_tests.rs`).
- **9G (Uygulandı · Test edildi · Yerel HTTPS + Native ELF doğrulandı):** `kadir paket ekle/kur/kaldır/güncelle/listele/bilgi/denetle/temizle` CLI iş akışları, manifest-kilit işlem günlüğü ve çökme kurtarma (`islem.rs`, `paket_cli.rs`, `asama9g_tests.rs`).
- **Aşama 9 Kapsam Dışı (Sonraki aşamalar / 0.1.0+):** Paket yayımlama altyapısı, çoklu özel depo, Git bağımlılıkları, doğrudan URL bağımlılıkları, native C/Rust FFI paketleri, kurulum betikleri, dinamik kütüphane yükleme, tam çalışma zamanı sandbox'ı ve aynı paketin farklı ana sürümlerinin yan yana yüklenmesi.
## Aşama 10 — Genel Stabilizasyon, Güvenlik Denetimi ve 0.1.0 Sürüm Hazırlığı ✅ TAMAMLANDI (`0.1.0`)
- Linux x86-64 için `v0.1.0` yayımlandı; `cargo audit` (0 açık), glibc tcache bellek düzeltmesi, SQLx `AssertSqlSafe` incelemesi ve `KADIR_LEAK_CHECK=1` doğrulamaları tamamlandı.

## Aşama 11–20 — Olgunlaşma ve Modern Dil Özellikleri
- **Aşama 11 ✅ TAMAMLANDI:** Dil olgunluğu ve eksik özelliklerin kapsamlı analizi ([STAGE11-MATURITY-ANALYSIS.md](STAGE11-MATURITY-ANALYSIS.md)).
- **Aşama 12 (Alt Aşamalar):** ([STAGE12-DESIGN.md](STAGE12-DESIGN.md))
  - **12A ✅ TAMAMLANDI:** `sabit` / `değişken` bağlama ayrımı ve COW alias koruması.
  - **12B ✅ TAMAMLANDI:** `durum` (Enum / ADT) tanımı, oluşturma, eşitlik ve `KadirDurum` RC+COW runtime.
  - **12C ✅ TAMAMLANDI:** `eşle` desen eşleme, Maranget eksiksiz durum (`exhaustiveness`) ve ulaşılamayan kol denetimi, karar ağacı IR indirgemesi.
  - **12D ✅ TAMAMLANDI:** `Seçenek[T]` ve `Sonuç[T, H]` parametrik ADT çekirdeği ve monomorphization.
  - **12E ✅ TAMAMLANDI:** Closure'lar (tek satırlı, kısa, çok satırlı), `AD işi` birinci sınıf aktarımı, `KadirKapama` (`TUR_KAPAMA = 8`), `Ty::Func`/`Ty::EnvPtr`, `CallIndirect` ve eager `süz`/`dönüştür`/`katla`.
  - **12F-A ✅ TAMAMLANDI:** Kullanıcı tanımlı parametrik kayıt (`tür[T]`) ve enum (`durum[T]`) şablonları, iç içe `TypeSubst`, alan/varyant çıkarımı, sonlu recursive `BağlıListe[T]` ve büyüyen zincir koruması (`K0355` / `K0348`).
  - **12F-B..12F-E ⏳ Sıradaki:** Genel işler (`iş[T]`), özellikler/trait'ler (`özellik`/`uygula`) ve modüller arası generic entegrasyonu (tasarım ve onay bekliyor).
- **Aşama 13–20 ⏳ Planlandı:** Standart kütüphane genişletmesi (13), LSP & VS Code (14), `kadir test` & biçimlendirici (15), eşzamanlılık (16), IR optimizasyonu & kıyas (17), paket yayınlama & yerel yol (18), gerçek proje testleri (19), diğer platformlar & Wasm genişletmesi (20).

## Risk kaydı (en yüksekten)
| Risk | Etki | Önlem |
|---|---|---|
| Doğal dil gramerinin sessiz belirsizliği | Yanlış program | Kabul+ret test derlemi, grammar fuzz, "tek yorum" ilkesi |
| Ek motoru istisna patlaması | Yanlış hata | Kesme kaçış kapısı, istisna listesi test başına |
| Cranelift API kırılmaları | Derlenmeyen yapı | Sürüm kilidi, ince adaptör |
| İşlev çağrı kalıbı (D-10) yanlış seçilirse | Aşama 3'te gramer yeniden yazımı | Karar şimdi, kanıt programları 20 çağrı örneği |
| Runtime hata modeli sonradan eklenirse | Tüm kod üretimi yeniden | `err_check` baştan IR'da (yapıldı) |
| Tek geliştirici zaman kaybı | — | Aşama kapısı, "özelliği tamamlanmış sayma" politikası |
