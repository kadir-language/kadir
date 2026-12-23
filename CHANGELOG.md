# Değişiklik Günlüğü (CHANGELOG)

## [0.1.0] - 2026-12-23

**KADIR Programming Language** — İlk kamuya açık sürüm (**Linux x86-64 Native Compiler**, https://github.com/kadir-language/kadir).

### Eklenenler ve Tamamlananlar (Aşama 0–10)
- **Türkçe Doğal Söz Dizimi ve Morfoloji:** Türkçe büyük/küçük harf, NFC normalizasyonu, katı soru eki uyumu, iyelik/hâl eki çözümleme ve deterministik Türkçe hata raporları (`kadir-morphology`, `kadir-diagnostics`, `kadir-syntax`).
- **Tip Sistemi, IR ve Native Derleme:** Tip çıkarımlı statik analiz (`kadir-sema`), hedefe bağımsız KADİR IR (`kadir-ir`) ve Cranelift `0.139.0` arka ucu (`kadir-codegen`) ile Linux x86-64 ELF makine kodu üretimi.
- **Bellek Yönetimi ve Veri Yapıları:** RC + COW değer semantiği, listeler, sözlükler, kullanıcı tanımlı kayıt türleri (`tür tanımla` / `oluştur`) ve çok dosyalı modüller.
- **Standart Kütüphane ve Runtime:** Hata yakalama (`şunu dene ... bir hata çıkarsa`), dosya/klasör işlemleri, Unicode grafem kümesi tabanlı metin işleme, tarih/saat, JSON, HTTPS istemcisi, Axum HTTP sunucusu, WebSocket, SQLite veritabanı (`sqlx 0.9.1` + gömülü SQLite `3.54.1`), masaüstü GUI (`eframe`/`egui`) ve 2D oyun döngüsü.
- **Yerel Paket Yöneticisi ve CLI:** `kadir` REPL, `derle`, `çalıştır`, `denetle`, `ir`, `asm`, `yeni`, `paket`, `paketle`, `test`, `biçimle`, `bilgi`.

### Güvenlik ve Kararlılık Düzeltmeleri
- `sqlx` `0.8.6` $\to$ `0.9.1` ve `libsqlite3-sys` `0.30.1` $\to$ `0.40.0` (gömülü SQLite `3.54.1`) yükseltmesiyle `RUSTSEC-2026-0459` (`CVE-2026-119375`) giderildi.
- `kadir-runtime/src/kayit.rs` içinde ödünç işaretçi sahiplik aktarımından kaynaklanan çifte serbest bırakma (`glibc tcache_thread_shutdown` `SIGABRT`) kök nedeni düzeltildi.
- `kadir-runtime/src/db.rs` içindeki `AssertSqlSafe` kullanımları denetlendi, SQL enjeksiyonu regresyon testleri eklendi ve ham SQL güvenlik sınırı belgelendi.

### Deneysel / Tamamlanmamış Kapsam
- Windows, macOS, Android ve iOS hedefleri (nesne dosyası / proje şablonu düzeyinde; gerçek cihaz doğrulaması yapılmamıştır).
- WebAssembly kayıt desteği.
- Canlı Godot 4 editörü ve raylib derleme doğrulaması.
- Merkezi üretim paket deposu ve üretim Ed25519 güven anahtarı henüz aktif değildir.
