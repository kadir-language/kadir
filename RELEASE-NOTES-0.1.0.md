# KADİR 0.1.0 Sürüm Notları (Linux x86-64 Native Compiler)

Resmî tanım (EN): `KADIR Programming Language`  
Yayın tarihi: 2026-12-23  
Hedef platform: `x86_64-unknown-linux-gnu` (Linux x86-64)  
Depo: https://github.com/kadir-language/kadir (https://github.com/kadir-language)

## Resmî Kapsam
Bu sürüm **Linux x86-64** üzerinde yerel ELF çalıştırılabilir program derleme ve yürütme için onaylanmıştır:
- Türkçe doğal söz dizimi, morfoloji motoru ve katı ek/soru eki uyumu
- Değişkenler, koşullar, döngüler, işler (fonksiyonlar), özyineleme ve hata yakalama
- RC + COW değer semantikleriyle listeler, sözlükler ve kullanıcı tanımlı kayıtlar
- Çok dosyalı yerel modüller ve proje yönetimi (`kadir.toml`, `kadir.lock`)
- HTTP istemcisi/sunucusu, WebSocket, JSON ve SQLite veritabanı Runtime'ı
- Masaüstü GUI ve 2D oyun altyapısı
- Yerel paket yöneticisi ve çevrimdışı bağımlılık yönetimi

## Deneysel veya Henüz Tamamlanmamış Özellikler
- **Platform hedefleri:** Windows, macOS, Android ve iOS hedefleri deneyseldir (yalnızca nesne dosyası ve proje şablonu üretimi mevcuttur; gerçek hedef cihaz doğrulaması yapılmamıştır).
- **Wasm kayıt desteği:** Kullanıcı tanımlı kayıtların WebAssembly hedefinde doğrulaması henüz tamamlanmamıştır.
- **Oyun entegrasyonları:** Godot GDExtension ve raylib entegrasyonları canlı ortam doğrulaması beklemektedir.
- **Merkezi paket deposu:** Canlı merkezi üretim paket deposu ve üretim Ed25519 güven anahtarı henüz bulunmamaktadır; çevrimiçi üretim deposu varmış gibi kullanılmamalıdır.

## Bilinen Uyarılar ve Güvenlik Notları

### 1. Bakımsız (`unmaintained`) Bağımlılık Uyarıları
`cargo audit` taramasında **0 güvenlik açığı (`0 vulnerabilities`)** bulunmuştur. Ancak iki geçişli bağımlılık için bakımsızlık (`unmaintained`) uyarısı raporlanmaktadır ve bunların düzeltilmiş üst sürümü bulunmamaktadır:
- `paste 1.0.15` — `RUSTSEC-2024-0436` (unmaintained)
- `ttf-parser 0.25.1` — `RUSTSEC-2026-0192` (unmaintained)

Bu iki kayıt `cargo audit` tarafından güvenlik açığı değil, bakımsızlık uyarısı olarak sınıflandırılmaktadır ve Linux hedefindeki aktif bağımlılık ağacında yer almamaktadır.

### 2. SQL Runtime Güvenlik Sınırı (`AssertSqlSafe`)
`kadir_db_calistir` ve `kadir_db_sorgula` genel amaçlı SQL çalıştırma arayüzleridir. `sqlx::AssertSqlSafe` SQL metnini temizlemez veya SQL enjeksiyonuna karşı otomatik koruma sağlamaz. Kullanıcı verileri hiçbir zaman metin birleştirme (`"{değer}"`) ile sorgu metnine eklenmemeli; daima `?` yer tutucuları ve `parametreleriyle` bağlanmalıdır:

```kadir
veritabanına "uygulama.db" dosyası üzerinden bağlan, bağlantıyı db olarak aklında tut.
paramlar ["Kadir"] olsun.
db üzerinde "INSERT INTO kullanicilar (ad) VALUES (?)" SQL komutunu paramlar parametreleriyle çalıştır.
db veritabanını kapat.
```

## Kurulum ve Kaldırma (Linux x86-64)

### 1. Bütünlük Doğrulaması
```bash
sha256sum -c kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256
```

### 2. Kurulum
```bash
tar -xzf kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
cd kadir-0.1.0-x86_64-unknown-linux-gnu
./install.sh
```
Varsayılan olarak ikili ve runtime kitaplığı `$HOME/.local/share/kadir/bin` altına kurulur ve `$HOME/.local/bin/kadir` sembolik bağlantısı oluşturulur (`KADIR_PREFIX` ve `KADIR_BIN_DIR` ile özelleştirilebilir).

### 3. Kaldırma
```bash
./uninstall.sh
# veya kurulu dizinden:
"$HOME/.local/share/kadir/uninstall.sh"
```
