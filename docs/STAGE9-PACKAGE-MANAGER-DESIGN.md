# KADİR Aşama 9A — Paket Yöneticisi ve Harici Kütüphaneler Tasarım Raporu (Revize)

> **Durum:** Tasarım tamamlandı ve Aşama 9B–9G ile uygulandı (üretim deposu/anahtarı henüz bulunmadığından çevrimiçi akışlar yerel TLS 1.3 test sunucusuyla doğrulandı).

---

## 1. Mevcut Mimarinin Değerlendirilmesi

KADİR derleyicisinin bugünkü yapısı (Aşama 0–8), paket yöneticisini mevcut modül, semantik analiz ve IR katmanlarını bozmadan üzerine eklemeye uygundur:

| Bileşen | Bugünkü Durum | Aşama 9'da Kullanımı |
|---|---|---|
| `kadir.toml` (`kadir-cli/src/proje.rs`) | `[paket]` (`ad`, `surum`, `tur`, `giris`) ve `[platform]` (`kimlik`) bölümlerini üretir. | Uygulama ve kütüphane manifesti olarak `[bagimliliklar]`, `[moduller]`, `kadir_surumu`, `kimlik` alanlarıyla genişletilir. |
| `load_modules_for_root` (`kadir-cli/src/main.rs`) | Yerel `.ak` modüllerini post-order DFS ile çözer; `..`, mutlak yol ve `canonicalize + starts_with(project_dir)` ile yol/symlink kaçışını, döngüleri ve ad çakışmalarını engeller. | Yerel proje kökü ile kilitlenmiş paket önbelleği köklerini birbirinden yalıtılmış olarak çözecek şekilde genişletilir. |
| `kadir_sema::check_with_modules` | `ImportedModule` listesini alıp modül gizliliği (`exported_funcs`/`exported_records`) uygular ve tek `TProgram` üretir. | Paket modülleri de `ImportedModule` olarak verilir; IR ve Cranelift katmanları değişmez. |
| `kadir-ir` & Cranelift (`cranelift.rs`) | Birleşik `TProgram`'ı tek yerli Linux x86-64 ELF ikilisine dönüştürür. | Harici `.ak` kaynak paketleri aynı yerli ikiliye bağlanır. |
| `kadir-runtime` (`dosya.rs`, `http_istemci.rs`) | Atomik dosya yazımı, UTF-8 doğrulama, `reqwest` + `rustls` (TLS 1.2/1.3 sertifika doğrulaması açık). | CLI katmanında güvenli HTTPS indirme + `Ed25519` indeks doğrulama + `SHA-256` kontrolü ile kullanılır. |
| `kadir-syntax` (`lexer.rs`, `parser.rs`) | `-` karakteri çıkarma operatörüdür (`TokKind::Minus`); tanımlayıcılar tire içeremez. | Kaynak kodda tireli paket adları tırnaklı yol + takma adla (`"ornek-matematik" kütüphanesini mat olarak kullan.`) ayrıştırılır. |

---

## 2. Önerilen Paket Formatı ve Manifest / Kilit Kuralları

İlk sürümde paketler **yalnızca KADİR kaynak kodu kütüphaneleridir (`.ak`)**.

### Yerel Modül ve Paket Farkı
- **Yerel modül:** Proje klasörü içindeki `.ak` dosyasıdır; sürümü, lisansı veya dış bağımlılığı yoktur.
- **Paket:** Benzersiz `kimlik` (`org.kadir.matematik`), SemVer `surum`, lisans, `kadir_surumu`, giriş dosyası, alt modüller ve bağımlılıklar içeren, `SHA-256` özetleriyle doğrulanan yeniden kullanılabilir kütüphanedir.

### `kadir.toml` Kuralları
- **`[paket]` alanı:** Hem uygulama projeleri (`tur = "konsol" | "masaustu" | ...`) hem kütüphane paketleri (`tur = "kutuphane"`) aynı `[paket]` yapısını kullanır. Kütüphane paketlerinde `ad`, `kimlik` (benzersiz ters alan adı), `surum`, `aciklama`, `yayimci`, `lisans`, `kadir_surumu`, `giris` zorunludur.
- **`[moduller]` alanı:** Paketin birden fazla `.ak` alt modülünü dışarıya eşlemek için kullanılır (ör. `vektor = "src/vektor.ak"`).
- **`[bagimliliklar]` alanı:**
  - Doğrudan bağımlılıklar: `ornek-matematik = "^1.2.0"` veya kesin sabitleme `ornek-matematik = "=1.2.3"`.
  - Geçişli bağımlılıklar: Çözümleyici, her paketin kendi `kadir.toml` içindeki `[bagimliliklar]` bölümünü okuyarak tam grafiği çıkarır.
  - Yerel klasör bağımlılığı (`{ yol = "../yerel" }`): Yalnızca yerel geliştirme içindir; **yayımlanmış paketlerde kesinlikle reddedilir**.

### `kadir.lock` Kilit Dosyası
- **Seçim nedeni:** `kadir.toml` aralık içerir; farklı makinelerde birebir aynı çıktıyı almak için çözümlenen kesin sürümler ve özetler `kadir.lock` içinde sabitlenir.
- **Sabit sıralama ve yazım:** `kadir.lock` her zaman `kimlik` alanına göre alfabetik sıralı deterministik TOML biçiminde yazılır (`kilit_surumu = 1`).
- **Tuttuğu alanlar (her paket için):**
  - `ad`, `kimlik`, `surum` (kesin SemVer), `kaynak` (depo kimliği/URL'si)
  - `arsiv_sha256` (indirilen `.tar.gz` arşivinin SHA-256 özeti)
  - `agac_sha256` (çıkarılmış dosya ağacının deterministik SHA-256 özeti)
  - `bagimliliklar` (çözümlenmiş kesin `kimlik = "surum"` listesi)
- **Değişmezlik ve geçersizlik:**
  - `kadir derle` / `kadir çalıştır` / `kadir denetle`: **Asla internete çıkmaz ve `kadir.lock` dosyasını kendiliğinden yenilemez.**
  - `kadir.toml` değişmişse ve `kadir.lock` ile uyumsuzsa derleme hata verir (`"kadir.toml değişmiş; önce 'kadir paket kur' veya 'kadir paket güncelle' çalıştır."`).

---

## 3. Sürüm Çözümleme Algoritması (Deterministik Geri İzlemeli SemVer)

İlk sürümde MVS yerine **Deterministik Geri İzlemeli (Backtracking) SemVer Çözümleyicisi** seçilmiştir. *(MVS eski sürümleri koruma eğilimindeyken, geri izlemeli çözümleyici en yeni uyumlu kararlı sürümleri tercih eder ve çakışmaları açıkça açıklar.)*

### Kesin Çözümleme Kuralları
1. **Kimlik esaslı tek-sürüm kuralı:** Aynı benzersiz `kimlik` değerine sahip paketten derleme grafiğinde **yalnızca bir sürüm** bulunabilir.
2. **Aday sıralaması (Deterministik):**
   - Kararlı sürümler (`1.2.3`) her zaman ön-sürümlere (`1.2.3-alfa.1`) tercih edilir; ön-sürüm yalnızca açık `=1.2.3-alfa.1` istendiğinde seçilir.
   - Uygun adaylar SemVer değerine göre **en yeniden en eskiye** sıralanır; eşitlik durumunda `kimlik` alfabetik sırası kullanılır.
3. **SemVer aralık kuralları (`0.x` dahil):**
   - `=1.2.3` → tam eşitlik
   - `>=A, <B` → alt ve üst sınır kesişimi
   - `^1.2.3` → `>=1.2.3, <2.0.0`
   - `^0.2.3` (`0.x` kuralı) → `>=0.2.3, <0.3.0` (küçük sürüm kırıcı sayılır)
   - `^0.0.3` (`0.0.x` kuralı) → `>=0.0.3, <0.0.4` (yama sürümü kırıcı sayılır)
   - `~1.2.3` → `>=1.2.3, <1.3.0`; `~0.2.3` → `>=0.2.3, <0.3.0`
4. **Çoklu bağımlılık kesişimi:** Aynı `kimlik` birden fazla paket tarafından farklı aralıklarla istenirse aralıkların kesişimi alınır. Kesişim boşsa veya alt bağımlılıklar çözülemiyorsa çözümleyici geri izler; tüm adaylar tükenirse çakışan paketlerin adını ve istedikleri aralıkları Türkçe raporlar:
   > `"Sürüm çakışması: 'oyun-fizik 1.0.0' paketi 'org.kadir.matematik ^1.0.0' istiyor, ancak 'grafik 0.5.0' paketi 'org.kadir.matematik ^2.0.0' istiyor."`
5. **Döngüsel bağımlılık ve derleyici uyumu:**
   - Ziyaret yığınında aynı `kimlik` tekrar görülürse döngü zinciriyle (`P1 -> P2 -> P1`) reddedilir.
   - `kadir_surumu` mevcut derleyici sürümüyle uyuşmayan adaylar elenir; uyuşan yoksa Türkçe hata verilir.

---

## 4. Arşiv Biçimi (`.tar.gz`) ve Açma Güvenliği

İlk sürüm için tek arşiv biçimi olarak **`.tar.gz`** (`gzip` + `ustar`) seçilmiştir. (`.zip` ikili biçim ve platform farkları nedeniyle ilk sürümde kapsam dışı bırakılmıştır.)

### Zorunlu Arşiv Güvenlik Kontrolleri
Arşiv önce geçici bir `.tmp` dosyasına indirilir; `arsiv_sha256` doğrulanmadan açılmaz. Açma sırasında geçici bir açma dizinine yazılır ve aşağıdaki kontrollerden herhangi biri başarısız olursa tüm geçici dosyalar silinir, kalıcı önbelleğe hiçbir şey taşınmaz:

| Kontrol | Kural / Sınır |
|---|---|
| İzin verilen giriş türleri | Yalnızca `RegularFile` ve `Directory` |
| Yasaklı giriş türleri | `Symlink`, `HardLink`, `FIFO`, aygıt dosyaları ve tüm özel girişler **derhal reddedilir** |
| Yol güvenliği | `..` bileşeni, mutlak yol (`/`, `C:\`), `\` karakteri veya boş yol bileşeni **reddedilir** |
| Gerçek yazma hedefi | Her dosya için `canonicalize(hedef_ust).starts_with(canonicalize(gecici_kok))` şartı doğrulanır |
| Yinelenen yollar | Aynı göreli yol arşivde iki kez geçemez |
| İzin verilen içerik | `kadir.toml`, `.ak` dosyaları ve proje varlıkları (çalıştırılabilir SUID/SGID izin bitleri temizlenir) |
| Sıkıştırılmış boyut sınırı | En fazla **32 MB** |
| Açılmış toplam boyut (Zip/Tar bomb koruması) | En fazla **128 MB** (akış okurken anlık sayaç ile durdurulur) |
| Tek dosya boyutu | En fazla **16 MB** |
| Dosya sayısı sınırı | En fazla **5.000** giriş |
| Yol uzunluğu ve derinlik | Yol en fazla **256 bayt**, dizin derinliği en fazla **16** |

---

## 5. Paket Bütünlüğü, Güven Modeli ve İmzalı İndeks

Üç kavram birbirinden kesin olarak ayrılır:
1. **HTTPS (TLS 1.2/1.3):** İstemci ile sunucu arasındaki ağ trafiğini şifreler (`rustls`, sertifika doğrulaması kapatılamaz); ancak sunucu ele geçirilirse tek başına içeriğin doğruluğunu kanıtlamaz.
2. **SHA-256 Özeti:** İndirilen `.tar.gz` arşivinin (`arsiv_sha256`) ve açılmış dosya ağacının (`agac_sha256`) beklenen baytlarla eşleştiğini doğrular.
3. **Dijital İmza (Ed25519 İmzalı Depo İndeksi):** İlk sürümde tekil yayıncı imzaları ertelense de, **merkezi deponun yayımladığı indeks `Ed25519` ile imzalanır** (`<paket>.json.sig`):
   - **Güven kökü:** Güvenilen depo genel anahtarları (`kid` + Ed25519 açık anahtarı) `kadir` ikilisinin içine gömülüdür.
   - **Anahtar rotasyonu:** İndeks imzası `kid` alanını taşır; derleyici güncellemelerinde eski ve yeni anahtarlar geçici olarak birlikte tanınır.
   - **Tekrar oynatma (Replay) koruması:** İndeks JSON'u monotonik artan `indeks_surumu` (`u64`) ve `gecerlilik_sonu` zaman damgası taşır. İstemci önbelleğindeki son `indeks_surumu`'ndan eski bir indeksi reddeder.
- **Derleme öncesi önbellek doğrulaması:** Önbellekteki salt-okunur dosya izinleri yerel bir değişiklikte tek başına koruma sağlamadığından, `kadir derle` her kullanımda önbellekteki paketin **`agac_sha256`** özetini yeniden hesaplayıp `kadir.lock` ile karşılaştırır; uyuşmazlıkta derlemeyi durdurur.
- **Canonical Tree Hash (`kadir-tree-v1`) Kuralları:**
  - Başlık etiketi: `kadir-tree-v1\n`.
  - Girdiler (`D` = Dizin, boş dizinler dahil; `F` = Normal Dosya) Unicode NFC normalizasyonlu göreli yol (`/` ayraçlı) UTF-8 bayt sırasıyla sıralanır.
  - Her dizin için `D <u32_be(yol_len)><yol_baytları>\n`; her dosya için `F <u32_be(yol_len)><yol_baytları><u64_be(boyut)><akış_sha256_32_bayt>\n` eklenir.
  - **Hariç tutulanlar:** Dosya sahibi, UID/GID, inode/dosya kimliği, oluşturma/değiştirme zamanı (`mtime`), izin bitleri (`chmod`) ve platforma özgü metadata. Böylece aynı ağaç Linux, Windows ve macOS'ta özdeş özet üretir.
- **Bilinen sınır (Dürüstlük notu):** `kadir.lock` ile `kadir.toml` tutarlılığını kontrol etmek, saldırgan tarafından proje reposundaki `kadir.lock` dosyasının elden değiştirilmesi durumunda kilidin özgün olduğunu tek başına kanıtlamaz; nihai güven kökü imzalı depo indeksidir.

---

## 6. Paket Deposu, Yayımlama ve Protokol Sınırları

> **Not:** Raporda geçen `https://paket.kadir-lang.org` adresi **yalnızca örnek depo adresidir**; henüz canlı çalışan bir hizmet değildir.

- **Seçilen model:** Tek **merkezi paket deposu** (çoklu depo *dependency confusion* riski nedeniyle, Git ve doğrudan URL bağımlılıkları değişkenlik ve bütünlük riski nedeniyle ilk sürümde ertelenmiş/reddedilmiştir).
- **Ad sahipliği ve yayımlama kuralları:**
  - Paket adı ve `kimlik` ilk-gelen-alır kuralıyla doğrulanmış yayıncı hesabına rezerve edilir; aynı ad veya aynı `kimlik` ikinci kez kaydedilemez.
  - **Değişmezlik (Immutability):** Bir `surum` yayımlandıktan sonra üzerine yazılamaz veya baytları değiştirilemez.
  - **Kullanımdan kaldırma (Yank):** Hatalı veya güvensiz sürüm silinmez; indekste `kaldirildi = true` işaretlenir (`kadir paket ekle`/`güncelle` yeni projeler için seçmez, mevcut `kadir.lock` dosyaları kırılmaz).
  - **Yayımlama öncesi kontroller:** Depo sunucusu kabul etmeden önce `kadir.toml` şemasını, `yol` bağımlılığı olmamasını, `.ak` ayrıştırma/tip denetimini ve arşiv güvenlik sınırlarını doğrular.
- **Depo protokolü adres yapısı:**
  - İndeks: `<DEPO_URL>/indeks/<paket_adi>.json` ve `<DEPO_URL>/indeks/<paket_adi>.json.sig`
  - Arşiv: `<DEPO_URL>/paketler/<paket_adi>/<surum>.tar.gz`
- İlk sürümde `kadir paket yayimla` zorunlu değildir; depo yönetimi ayrı bir sunucu/yönetim sürecidir.

---

## 7. Çalıştırılabilir Kod Güvenliği Uyarısı

- **Kurulum zamanı:** `kadir paket ekle` / `kur` sırasında **hiçbir betik, `build.rs`, `post-install` kancası veya kabuk komutu çalıştırılmaz**.
- **Çalışma zamanı (Kritik ayrım):** `.ak` kaynak kodu paketlerindeki işler, kullanıcının programı çalıştırıldığında **uygulamanın tüm yetkileriyle** (dosya okuma/yazma, HTTP istekleri, veritabanı, sistem erişimi) çalışır.
- Bu nedenle paketin güvenli arşivden açılmış olması, içindeki KADİR kodunun güvenilir olduğu anlamına gelmez. `kadir paket ekle` çalıştırıldığında kullanıcıya bu konuda açık bir uyarı gösterilir.

---

## 8. Önbellek, Temizleme ve Çevrimdışı Çalışma

- **Önbellek konumu:** `~/.kadir/önbellek/<kimlik>/<surum>/` (veya `KADIR_HOME`).
- **Çevrimdışı çalışma:** `kadir.lock` ve ilgili sürümlerin `agac_sha256` doğrulanmış kopyaları önbellekteyse `kadir derle` ve `kadir paket kur --cevrimdisi` tamamen internetsiz çalışır.
- **`kadir paket temizle` davranışı:** Paket önbelleği bilgisayardaki tüm projeler tarafından ortak kullanıldığından derleyici başka projelerin çevrimdışı derlemelerini bozacak varsayılan silme yapmaz:
  - Varsayılan modda doğrulanmış paketleri sırf mevcut projenin `kadir.lock` dosyasında bulunmuyor diye **silmez**; yalnızca bozuk veya yarım kalmış geçici girdileri (`.tmp`, eksik `kadir.toml`) temizler.
  - `--yas <gün>` ve `--tumu` açık seçeneklerinde silinecek adayları önce listeler, başka projelerin çevrimdışı derlemelerinin etkilenebileceğini bildirir, aktif `.kilit` kilitlerini korur ve açık onay (`--onayla` veya etkileşimli `evet`) olmadan silmez.
  - Hiçbir kaynak projeyi, `kadir.toml`'ı veya `kadir.lock`'ı değiştirmez.

---

## 9. Paket İsimleri, KADİR Grameri ve Modül Bütünleşmesi

### Lexer / Parser Uyum Çözümü
Mevcut `kadir-syntax` lexer'ında `-` karakteri çıkarma operatörüdür (`TokKind::Minus`); bu nedenle `ornek-matematik kütüphanesini kullan.` cümlesi `ornek` eksi `matematik` olarak ayrıştırılır ve sözdizimi hatası verir.

KADİR'in doğal Türkçe gramerini ve mevcut operatörleri bozmadan kesin kural:
1. **`kadir.toml` içinde** paket adı tireli olabilir (`ad = "ornek-matematik"`).
2. **`.ak` kaynak kodunda:**
   - Tire içeren veya takma ad verilmek istenen paketler **tırnaklı ad + zorunlu tanımlayıcı takma ad** ile kullanılır:
     ```text
     "ornek-matematik" kütüphanesini mat olarak kullan.
     mat kütüphanesindeki topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
     ```
   - Tire içermeyen paketlerde (`ad = "matematik"` veya `ornek_matematik`) doğrudan kullanım da geçerlidir:
     ```text
     matematik kütüphanesini kullan.
     ```
   - Alt modül kullanımı: `"ornek-matematik/vektor" kütüphanesini vektor olarak kullan.`
3. **Çakışma ve kapsam kuralları:**
   - Yerel `.ak` modülü ile harici paket adı aynıysa sessiz seçim yapılmaz; Türkçe hata ile `... olarak kullan.` takma adı istenir.
   - Standart kütüphane adları (`sistem`, `dosya`, `metin`, `zaman` vb.) ayrılmıştır; paket/yerel modülle gölgelenemez.
   - Takma ad (alias) çakışması derleme zamanı hatasıdır.
   - Her paket kendi yalıtılmış modül alanında çözümlenir (ana projenin yerel dosyalarına erişemez).
   - Hata mesajlarında hem paket adı/kimliği hem modül adı açıkça gösterilir.

---

## 10. Türkçe CLI Komutları

| Komut | İşlev | Değişen Dosyalar | İnternet? |
|---|---|---|---|
| `kadir paket ekle <ad> [@sürüm]` | Paketi `kadir.toml`'a ekler, çözer, indirir, uyarıyı gösterir, `kadir.lock`'ı günceller. | `kadir.toml`, `kadir.lock`, önbellek | Evet |
| `kadir paket kur [--cevrimdisi]` | `kadir.lock` (yoksa `kadir.toml`) üzerinden eksik paketleri kurar; kilit sürümlerini değiştirmez. | `kadir.lock` (yoksa), önbellek | Yalnızca eksikse ve çevrimiçi modda |
| `kadir paket kaldır <ad>` | Paketi `kadir.toml`'dan siler, `kadir.lock`'ı günceller. | `kadir.toml`, `kadir.lock` | Hayır |
| `kadir paket güncelle [ad]` | `kadir.toml` aralıkları içinde en yeni uyumlu sürümleri çözüp `kadir.lock`'ı yeniler. | `kadir.lock`, önbellek | Evet |
| `kadir paket listele` | Doğrudan ve geçişli bağımlılık ağacını gösterir. | Yok | Hayır |
| `kadir paket bilgi <ad>` | Paket sürümü, kimliği, lisansı, özeti ve modüllerini gösterir. | Yok | İsteğe bağlı |
| `kadir paket temizle [--yas N] [--tumu] [--onayla]` | Varsayılan olarak geçici/bozuk önbellek kalıntılarını, açık seçenekle eski/tüm önbelleği onay alarak temizler. | Yalnızca önbellek | Hayır |

---

## 11. Test Planı (9B–9G Kabul Kriterleri)

- **Manifest & Çözümleyici:** Geçerli/hatalı `kadir.toml`, eksik bağımlılık, SemVer aralıkları (`^`, `~`, `=`, `0.x`, ön-sürüm), geçişli bağımlılık, döngüsel bağımlılık (`P1 -> P2 -> P1`), sürüm çakışması izi, uyumsuz `kadir_surumu`.
- **Kilit & Çevrimdışı:** `kadir.lock` deterministik yazım/okuma, elle bozulan `kadir.lock` tespiti, `--cevrimdisi` derleme, `kadir derle` sırasında ağ çağrısı yapılmadığının doğrulanması, önbellekteki dosyanın değiştirilmesi durumunda `agac_sha256` hatası.
- **Güvenlik & Arşiv:** Sahte `arsiv_sha256`, geçersiz/eksik `Ed25519` indeks imzası, replay (düşük `indeks_surumu`), bozuk `.tar.gz`, `../` ve mutlak yol path traversal, arşiv içi `Symlink`/`HardLink`, zip/tar bomb (32 MB / 128 MB / 5.000 dosya), yerel modül symlink kaçış testi.
- **Bütünleşme:** Tireli paket adı (`"ornek-matematik" kütüphanesini mat olarak kullan.`), yerel modül/paket çakışması, alias çakışması, paket içi gizlilik, paket kayıt/işlerinin tek Linux x86-64 ELF'ye derlenip `KADIR_LEAK_CHECK=1` ile sıfır sızıntı vermesi ve Aşama 0–8'in 97 testinin yeşil kalması.

---

## 12. Alt Aşama Yol Haritası

| Alt Aşama | İçerik |
|---|---|
| **9A** | Tasarım, güvenlik değerlendirmesi ve belge tutarlılığı (**Tamamlandı — Revize**) |
| **9B** | `kadir.toml` bağımlılık ayrıştırıcısı ve deterministik `kadir.lock` okuyucu/yazıcısı |
| **9C** | Deterministik geri izlemeli SemVer çözümleyicisi + `0.x` kuralları + Türkçe çakışma izi |
| **9D** | Güvenli `.tar.gz` açıcı, `agac_sha256` + `arsiv_sha256` ve önbellek doğrulaması |
| **9E** | HTTPS depo istemcisi (`rustls`) + `Ed25519` imzalı indeks doğrulama + yerel test sunucusu |
| **9F** | `"..." kütüphanesini ... olarak kullan.` grameri + paket/yerel modül birleştirici |
| **9G** | `kadir paket ...` CLI komutları + güvenlik/çevrimdışı testler + native ELF doğrulaması |

---

## 13. Ertelenen Özellikler ve Çözülemeyen Riskler

- **Ertelenenler:** Yayıncı (bireysel geliştirici) kriptografik imzaları, `kadir paket yayimla`, çoklu/özel depo, Git/URL bağımlılıkları, aynı paketin birden fazla ana sürümünü yan yana bağlama, C/Rust native FFI paketleri.
- **Çözülemeyen riskler (İlk sürümde açıkça kabul edilenler):**
  - *Güvenilmeyen `.ak` kodu:* Kurulumda kod çalışmasa da paket işleri çağrıldığında uygulamanın tüm yetkileriyle çalışır; tam sandbox/yetki kısıtlaması sonraki aşamalara aittir.
  - *Kilit dosyası elden değiştirme sınırı:* Proje deposundaki `kadir.lock` elden değiştirilirse derleyici bunu kendi başına fark edemez; güven kökü imzalı depo indeksidir.
