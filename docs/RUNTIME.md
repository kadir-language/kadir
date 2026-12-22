# Runtime Tasarımı

## 1. Biçim
`kadir-runtime` crate'i **`staticlib` + `rlib`** üretir: `libkadir_runtime.a`. Derleyici çıktıyı `cc` ile bu kitaplığa bağlar. Sonuç: kullanıcıya yalnızca tek yürütülebilir dosya. **Şart:** Python, Rust araç zinciri veya `kadir` gerekmez. Rust statik kitaplıkları platforma göre ek sistem kitaplıklarına (`libc`, `libgcc_s`, `libm`, `libpthread`, `libdl` …) bağımlı olabilir; gerçek liste her hedefte `readelf -d` / `ldd` ile **ölçülür ve ROADMAP/RUNTIME içinde kayda geçirilir** (Linux ölçümü: bkz. Aşama 1 raporu). (Windows/macOS'ta aynı yaklaşım; ⏳ kendi `lld` ile bağlama.)
Çalışma zamanı **Python, Rust araç zinciri, `kadir` derleyicisi gerektirmez**. `panic = "abort"`, böylece Rust panik açılımı (unwinding) FFI sınırını geçmez (UB önlemi).

## 2. ABI kuralları
- Sınırdaki her fonksiyon `#[unsafe(no_mangle)] pub extern "C" fn kadir_*` (Rust 2024: `no_mangle` artık `unsafe` öznitelik; düz `#[no_mangle]` derlenmez).
- Sınırdaki her yapı `#[repr(C)]`. Rust `String/Vec/Option/Result` **sınırı geçmez**.
- Karar: **opak tutamaç (handle)**. Üretilen kod `Metin`, `Liste`, `Sözlük` için yalnızca `*mut KadirMetin` gibi opak işaretçi bilir; içerik Runtime'a aittir. Böylece düzen sonradan değişebilir (ABI sürümü: `kadir_abi_surumu() -> u32`, derleyici ile Runtime sürümü uyuşmazsa bağlama aşamasında hata).
- Ortak başlık `#[repr(C)] struct Baslik { rc: u32, tur: u32 }` (yalnız sayaç Runtime'ın içinde; derleyici retain/release için **çağrı** kullanır, alanı doğrudan değiştirmez → atomik/atomik olmayan seçimi gizli).

## 3. Bileşenler (ilk sürümlerdeki sıra)
| Bileşen | Aşama | Not |
|---|---|---|
| Başlatma/çıkış, `kadir_ana` köprüsü | 1 | `main` C'de değil Runtime'ta: argüman, stdout tamponu, çıkış kodu |
| Konsol çıktı (`kadir_yaz_metin/tam/ondalık/mantık`) | 1–2 | UTF-8, satır sonu, tamponlu |
| Metin (RC, UTF-8) | 2–3 | birleştirme, karşılaştırma (Türkçe sıra), biçimlendirme |
| Sayısal (kontrollü ops, `//`, `%`) | 2 | taşma/sıfıra bölme → hata |
| Liste, Sözlük | 3 | COW; sözlük ekleme sıralı, açık-adreslemeli hash (SipHash-1-3 `std`'den kopya değil, kendi sabit anahtarlı FNV/ahash? → D-20) |
| Girdi (stdin satırı) | 3 | |
| Dosya (oku/yaz/ekle, klasör) | 4 | `std::fs`; hata eşleme `io::ErrorKind` → Türkçe kod |
| Tarih/saat, sistem bilgisi | 4+ | yalnızca izin gerektirmeyen bilgi |
| Ağ, HTTP, WebSocket | 5 | mevcut Rust kitaplıkları, ayrı opsiyonel runtime paketleri (derleme boyutunu şişirmemek için kullanılmayan paketler bağlanmaz) |
| İş parçacığı/eşzamanlılık | 5+ | |

## 4. Hata modeli (kritik karar)
- Runtime'ta **panik yok**; her çalışma zamanı hatası `KadirHata` (`#[repr(C)] {kod: u32, mesaj: *mut KadirMetin}`) ile döner.
- **Fonksiyon sözleşmesi:** `fn kadir_x(..., hata: *mut *mut KadirHata) -> sonuç` ya da özel `kod` dönüşü; üretilen kod **her çağrıdan sonra** `err_check` ile dallanır. Dene bloğu içindeyse işleyiciye, değilse çağıran işe (hata yayılımı), `ana`'ya ulaşırsa Runtime "program hata ile bitti" mesajını yazar ve çıkış kodu **1** (kullanıcı programı hatası), **2** (derleyici/iç hata).
- Alternatif (reddedildi): `setjmp/longjmp` (RC temizliğini bozar); Rust unwinding (ABI sınırı UB).
- Hata kodları (kararlı, belgelenmiş): `SIFIRA_BOLME, TASMA, SIRA_YOK, ANAHTAR_YOK, DOSYA_YOK, IZIN_YOK, DISK_DOLU, GECERSIZ_SAYI, GIRDI_SONU, BELLEK_YETMEDI, GECERSIZ_UTF8…`

## 5. Bellek
Ayırıcı: `std::alloc` (global). Kendi ayırıcı yazma yok. `kadir_bellek_yetmedi` → hata. Sızıntı testi: Runtime'ın testlerinde sayaç (ayrılan − serbest) 0 olmalı; Aşama 3'te Valgrind/ASan koşulu.

## 6. Test
Runtime, saf Rust birim testleriyle **ve** C benzeri çağrı yapan küçük entegrasyon testleriyle (bir `.c` sürücü, ABI doğrulama) sınanır. ABI yapıları `size_of/align_of` doğrulama testleriyle sabitlenir.

## 7. Güvenlik sınırı
KADİR programları **kullanıcı kipinde** çalışır. Ayrıcalık yükseltme, ham donanım erişimi, `/dev/mem` vb. dilin çekirdeğinde **yoktur**; "sistem programlama" ⏳ özellikleri (düşük seviyeli bellek, FFI) ayrı `güvensiz` kapsamında ve ayrı kitaplık olarak, bilinçli açma ile gelecektir.
