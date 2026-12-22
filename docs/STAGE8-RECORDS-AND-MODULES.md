# KADİR Aşama 8 — Dil Tasarımı: Kullanıcı Tanımlı Türler, Kayıtlar ve Modüller

Bu belge, Aşama 8A kapsamında kullanıcı tanımlı kayıt türlerinin (`tür tanımla`), kayıt oluşturma ve alan erişiminin (Türkçe iyelik/hâl ekleri dahil), iç içe kayıtların RC+COW bellek modelinin ve modül/çok-dosyalı derleme sisteminin kesin söz dizimi, anlam ve hata kurallarını tanımlar.

---

## 1. Kullanıcı Tanımlı Türler (Kayıtlar)

### 1.1. Tür Tanımlama Söz Dizimi
Tür tanımları yalnızca programın veya modülün üst düzeyinde yapılabilir. Varsayılan olarak tanımlandığı modüle özeldir.

```text
kişi diye bir tür tanımla:
    ad metin türünde olsun.
    yaş tam sayı türünde olsun.
    bakiye ondalıklı sayı türünde olsun.
tamamdır.
```

#### Desteklenen Alan Türleri
| KADİR Tür İfadesi | İç Tip (`Ty`) |
|---|---|
| `tam sayı` | `Ty::Tam` |
| `ondalıklı sayı` | `Ty::Ondalik` |
| `metin` | `Ty::Metin` |
| `mantıksal` / `doğru/yanlış` | `Ty::Mantik` |
| `<tür> listesi` | `Ty::Liste(Box<Ty>)` |
| `<k> -> <v> sözlüğü` | `Ty::Sozluk(Box<Ty>, Box<Ty>)` |
| `<kayıt_adı>` | Aynı modüldeki kayıt türü (`Ty::Kayit`) |
| `<modül> kütüphanesindeki <kayıt_adı>` | Dışa açılmış modül kayıt türü |

#### Geçersiz Durumlar ve Hata Kuralları
- Aynı isimde iki tür tanımlanamaz (Türkçe büyük/küçük harf duyarsız anahtar: `Ident.key`).
- Aynı tür içinde iki alan aynı anahtara sahip olamaz.
- **Sonsuz boyutlu kayıt engeli:** Bir kayıt türü doğrudan veya başka bir kayıt üzerinden dolaylı olarak kendisini alan olarak içeremez (`A -> B -> A` yasaktır). Ancak `A listesi` veya `metin -> A sözlüğü` gibi heap tabanlı dinamik koleksiyonlar sonlu işaretçi boyutuna sahip olduğu için izin verilir.

---

## 2. Kayıt Oluşturma ve Alan İşlemleri

### 2.1. Kayıt Oluşturma
```text
kadir diye bir kişi oluştur:
    adı "Kadir" olsun.
    yaşı 25 olsun.
    bakiyesi 1500.50 olsun.
tamamdır.
```
Başka bir modülden gelen tür için:
```text
kadir diye kişiler kütüphanesindeki kişi oluştur:
    adı "Kadir" olsun.
    yaşı 25 olsun.
tamamdır.
```
İç içe kayıt oluşturma:
```text
kadir diye bir kişi oluştur:
    adı "Kadir" olsun.
    adresi diye bir adres oluştur:
        şehri "İstanbul" olsun.
        ilçesi "Kadıköy" olsun.
    tamamdır.
tamamdır.
```
- **Tamlık kuralı:** Türdeki bütün alanlar oluşturulma sırasında tam olarak bir kez atanmalıdır. Eksik, fazla veya tekrarlanan alanlarda Türkçe derleme hatası verilir.
- **Gölgeleme yasağı:** Oluşturulan kayıt değişkeni (`kadir`) kapsamda zaten varsa hata verilir.

### 2.2. Türkçe İyelik ve Hâl Eklerinin Çözülmesi
Alan atama (`adı ... olsun.`), alan okuma (`kadir'in adını de.`) ve alan güncelleme (`kadir'in yaşı artık 26 olsun.`) ifadelerinde alan adları `kadir-morphology` (`resolve_in_scope`) motoru ile mevcut kayıt türünün alan listesi üzerinden çözülür:
- `ad` → `adı`, `adını`, `adının`
- `yaş` → `yaşı`, `yaşını`, `yaşının`
- `bakiye` → `bakiyesi`, `bakiyesini`
- `şehir` → `şehri`, `şehrini`
- `adres` → `adresi`, `adresini`, `adresinin`
- **Belirsizlikte tahmin yok:** Bir sözcük aynı kayıtta birden fazla alana eşleşirse açık belirsizlik hatası verilir.

### 2.3. Alan Okuma ve İç İçe Erişim
```text
kadir'in adını de.
kadir'in adresinin şehrini de.
toplam_yas, kadir'in yaşı + 5 olsun.
```
- İlgi eki (`'in`, `'ın`, `'un`, `'ün`, `'nın`, `'nin`, `'nun`, `'nün`) ile hedef kayıt veya ara kayıt alanı ayrıştırılır.

### 2.4. Alan Güncelleme
```text
kadir'in yaşı artık 26 olsun.
kadir'in adresinin ilçesi artık "Beşiktaş" olsun.
```
- Alan türü ile yeni değerin türü uyuşmalıdır.

---

## 3. Bellek Modeli, RC + COW ve Yapısal Eşitlik

### 3.1. Runtime Düzeni (`KadirKayit`)
- `TUR_KAYIT: u32 = 6`
- `KadirBaslik` (`rc: u32`, `tur: u32`) ile başlar; ardından `tur_kimligi: u32`, `alan_sayisi: u32`, `tipler: *mut u8` (`ELEM_TAM`, `ELEM_ONDALIK`, `ELEM_MANTIK`, `ELEM_HEAP`) ve `alanlar: *mut u64` gelir.
- Tüm heap alanları (`Metin`, `Liste`, `Sozluk`, `Kayit`) `kadir_nesne_retain` / `kadir_nesne_release` yaşam döngüsüne dahildir; `KADIR_LEAK_CHECK=1` altında sıfır canlı nesne garantisi korunur.

### 3.2. Değer Semantiği (COW)
- `kişi2, kişi1 olsun.` ataması `kişi1`'i `retain` eder (`rc = 2`).
- `kişi1'in yaşı artık 30 olsun.` çalıştırıldığında `rc > 1` ise `KadirKayit` kopyalanır (yeni kopyada `rc = 1`, heap alanlar `retain` edilir, eski referans `release` edilir). `kişi2` etkilenmez.
- İç içe alan güncellemesinde (`kadir'in adresinin ilçesi artık "Beşiktaş" olsun.`), iç kayıt COW ile güncellenip ardından dış kayıt da COW ile güncellenir.

### 3.3. Yapısal Eşitlik
- Aynı kayıt türündeki iki değer `eşit mi?` / `farklı mı?` ile karşılaştırılabilir; alanlar özyinelemeli olarak değer bazlı karşılaştırılır.

---

## 4. Modül Sistemi ve Çok Dosyalı Derleme

### 4.1. Modül İçe Aktarma ve Dışa Açma
- İçe aktarma:
  ```text
  matematik kütüphanesini kullan.
  araçlar/dosyalar kütüphanesini kullan.
  ```
- Dışa açma (modül üst düzeyinde):
  ```text
  topla işini dışarıya aç.
  kişi türünü dışarıya aç.
  ```
- Nitelikli kullanım:
  ```text
  matematik kütüphanesindeki topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
  ```

### 4.2. Çözümleme, Güvenlik ve Hata Kuralları
- Modül dosyaları ana `.ak` dosyasının bulunduğu proje klasörüne göre çözümlenir (`<yol>.ak`).
- `..` veya mutlak yol (`/`) ile proje klasörü dışına çıkan yollar güvenlik hatası ile reddedilir; ayrıca `std::fs::canonicalize` + `starts_with(project_dir)` denetimiyle proje klasörü dışına işaret eden sembolik bağlantılar (symlink) da engellenir.
- Wasm arka ucu (`crates/kadir-codegen/src/wasm.rs`) yalnızca temel türleri desteklediğinden kayıtların WebAssembly üretimi henüz uygulanmamıştır (Cranelift native ELF tam doğrulandı; Wasm desteği ertelendi).
- Eksik modül dosyası, aynı dosyada yinelenen `kullan` bildirimi, aynı yerel ada düşen modül adı çakışması (`a/ortak` ve `b/ortak`), dışa açılmamış öğeye erişim ve döngüsel bağımlılık (`A -> B -> A`) derleme zamanında Türkçe hata ile durdurulur.
- Elmas bağımlılıklar (birden fazla modülün aynı ortak modülü kullanması) geçerlidir ve ortak modül tek kez derlenir.
- Çok dosyalı derlemede tüm modüllerin türleri, işleri ve başlatma akışları tek bir `kadir-ir` modülünde birleştirilip Cranelift ile tek yerel çalıştırılabilir dosyaya bağlanır.
