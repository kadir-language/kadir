# Teknik Karar Kayıtları (ADR)

Durum: **Önerilen** = senin onayını bekliyor. **Sorulu** = açık soru, karar senin.

| No | Karar | Durum |
|---|---|---|
| D-01 | Boru hattı: Parser → Çözümleyici(ek motoru), ek motoru lexer'dan sonra değil | Önerilen |
| D-02 | **REVİZE:** `olsun` YALNIZ yeni değişken (varsa hata); `artık … olsun` YALNIZ güncelleme (yoksa hata); gölgeleme yok | **ONAYLI** |
| D-03 | Blok: `:` aç, `tamamdır.` kapa, girinti anlamsız | Önerilen |
| D-04 | Sıra sayısı `2'nci` (`2.` değil); ondalık nokta, `3,5` hata | Önerilen |
| D-05 | Elle yazılmış lexer + elle yazılmış özyinelemeli iniş ayrıştırıcı + kalıp tablosu. LALRPOP/Chumsky/Logos **kullanılmaz** | Önerilen |
| D-06 | Kendi IR; arka uç trait'i | Önerilen |
| D-07 | Zemberek derleyiciye bağlanmaz (yavaş bakım, JVM) | Önerilen |
| D-08 | Tip çıkarımlı statik tip; işlevler çağrıya göre türlenir | Önerilen |
| D-09 | Değer semantiği + RC + COW; GC yok | Önerilen |
| D-10 | Sadeleştirilmiş A: gövdede ilk cümle `P1 ve P2 sayıları al.`, çağrı cümle: `topla işini 10 ve 20 ile yap, sonucu X olarak aklında tut.` İfade içi çağrı ertelendi | **ONAYLI** (Aşama 3) |
| D-11 | İlk arka uç Cranelift, LLVM opsiyonel ikinci | Önerilen |
| D-12 | Wasm ayrı çıkış üretici (Cranelift Wasm üretmez) | Önerilen |
| D-13 | `dene` yalnız çalışma zamanı hatalarını yakalar | Önerilen |
| D-14 | `dur/geç` (`döngüden çık`, `sonrakine geç`) eklenir | Önerilen |
| D-15 | `kayıt` (kullanıcı türü) ve modüller için gramer/AST'te yer ayrıldı, 0.1'de yok | Önerilen |
| D-16 | Metin içi `{ad}` yerleştirme eklenir | Önerilen |
| D-17 | Sıralama/karşılaştırma: Türkçe alfabe tablosu, ICU yok | Önerilen |
| D-18 | `de` ekrana Türkçe virgül (`3,5`); dosya/makine çıktısı nokta (`3.5`) | **ONAYLI** |
| D-19 | Metin uzunluğu/indeksi: Unicode grafem kümesi (`unicode-segmentation` 1.14.0); liste indeksi eleman sırası | **ONAYLI** (REVİZE) |
| D-20 | Sözlük karması: sabit anahtarlı, deterministik; ekleme sırası korunur | Önerilen |
| D-21 | `/` her zaman Ondalık; `//` tabana bölme; `%` bölen işaretli; i64 taşma = hata | **ONAYLI** |
| D-22 | `boş` yalnız `boş liste/sözlük`; boş değer `yok`; null referans yok | Önerilen |
| D-23 | Crate sayısı 13 → 8 | Önerilen |
| D-24 | Soru eki ünlü uyumu zorunlu (hata + doğru biçim önerisi) | **ONAYLI** |
| D-25 | Tanımlayıcılar rakamla bitebilir; ek almaları kesmeyle (`oyuncu1'e`) | **ONAYLI** |
| D-26 | Bilinmeyen sözcüklerde ünsüz yumuşaması/ünlü düşmesi TAHMİN EDİLMEZ; yalnız istisna listesi + kesme | **ONAYLI** |
| D-27 | FFI: `#[unsafe(no_mangle)]` (Rust 2024); yürütülebilir şartı: Python/Rust/kadir yok, sistem kitaplıkları ölçülüp belgelenir | **ONAYLI** |
| D-28 | RC+COW; döngüsüzlük kanıtı MEMORY-MODEL §6; kayıt türünde yeniden değerlendirme maddesi | **ONAYLI (şartlı)** |
| D-29 | Elle yazılmış lexer/parser; kabul/ret, belirsizlik ve fuzz testleri zorunlu | **ONAYLI (şartlı)** |
| D-30 | `rust-toolchain.toml` ile 1.100.1 sabit; rustfmt+clippy; kullanıcı hesabına kurulum | **ONAYLI, uygulandı** |

---
## D-01 Ek motoru sırası
**Bağlam:** Ek çözümü kapsam ve tip bilgisine ihtiyaç duyar. **Karar:** Parser `Word` ham taşır; çözümleyici kapsamla çözer. **Sonuç:** Lexer/Parser sembol tablosundan bağımsız, deterministik, test edilebilir. **Alternatif:** lexer'a sembol tablosu sızdırmak — reddedildi.

## D-02 `olsun` anlamı
**Sorun:** Yazım hatası sessizce yeni değişken yaratabilir; Python'ın en büyük tuzağı. **Önlem:** yakın ad uyarısı + `artık` yazılırsa yalnız güncelleme. **Alternatif:** Her güncelleme için `artık` zorunlu (daha güvenli, daha az doğal; senin örneklerini bozar). Seçilen: örneklerini koru, uyarı ekle.

## D-04 Noktalar
`.` cümle sonu olduğu için `2.` (sıra) ve `3.5` (ondalık) çakışır. Türkçe ondalık virgülü `,` tanım virgülüyle ve listeyle çakışır. Sonuç: ondalık nokta, sıra sayısı kesmeli.

## D-05 Ayrıştırıcı seçimi
| | LALRPOP 0.23 | Chumsky | Elle yazılmış |
|---|---|---|---|
| Çakışma tespiti | ✓ otomatik | ✗ | ✗ (test ile) |
| Bağlama duyarlı sözcük rolleri | ✗ (harici lexer sabit) | kısmen | ✓ |
| Kalıba özel Türkçe hata | zor | iyi | **en iyi** |
| Bağımlılık/kararlılık | sağlıklı | 1.0 hâlâ alpha | yok |
Chumsky'yi **kararsız API** nedeniyle, LALRPOP'u **hata kalitesi ve bağlam ihtiyacı** nedeniyle eledim. Logos'u eledim çünkü cümle-bağlamlı kesmeli ek bağlama ve Türkçe harf kuralları elle yazılmış lexer ile daha açık; kazanç/ihtiyaç oranı düşük. **Risk:** Elle yazılmış ayrıştırıcıda belirsizlik gözden kaçabilir → kabul/ret test külliyatı ve fuzz **zorunlu**; ayrıca LALRPOP'ta *yalnızca test amaçlı* kardeş bir gramer yazılabilir (opsiyonel, Aşama 2+).

## D-08 Tip sistemi: bkz. TYPE-SYSTEM.md.

## D-10 İş çağrı kalıbı (KARAR VERİLDİ: sadeleştirilmiş A; aşağıdaki tartışma tarihsel)
- **A (senin):** `iki sayıyı topla diye bir iş oluştur: birinci ve ikinci sayıları al. …` / `10 ve 20 sayılarıyla topla işini yap`. En doğal; ama çok sayıda çekim kalıbı (çoğul+iyelik+araç), parametre adı bildirimi gövdede, ifade içinde kullanım yok.
- **B (önerim):** `topla diye bir iş oluştur, birinci ve ikinci verilince:` … / `topla işini 10 ve 20 ile yap, …` / ifade: `(topla işi 10 ve 20 ile)`. Tek çekim, kolay ayrıştırılır, ifade içi çağrı var.
- **C:** B + `iki sayıyı` gibi isteğe bağlı *tür adı* ipucu (`sayı`, `metin`, `liste`) — Aşama 3'te eklenebilir.
Önerim B (+ C isteğe bağlı). A'yı seçersen "kalıp sözlüğü" tasarımını (Aşama 3) ayrıca yapmalıyız ve maliyeti kabul etmelisin.

## D-12 Wasm
Cranelift yalnızca Wasm'ı *tüketir*. Wasm çıkış için IR → `wasm-encoder`. Yapısal kontrol akışı (`block/loop/if`) IR'nin serbest dallarından üretilmelidir. Aşama 5'te, IR'yı baştan "azaltılmış (reducible) CFG" tutarak (goto yok, ayrıştırıcı zaten yapısal üretir) kolaylaştırılmıştır.

## D-13 Hata yakalama
`dene` yalnızca *tanımlı çalışma zamanı hata kodlarını* yakalar. Derleme zamanı hataları programa dönüşmez. Gizli hata yutma korkusuna karşı: `bir hata çıkarsa` kolu **zorunludur**, boş kol uyarı verir.

## D-18 Ondalık çıktı
Türk kullanıcı `1,5` bekler; kaynakta `1.5` yazılır. **Öneri:** `de` Türkçe gösterir (`1,5`). Ödünç: çıktı başka programa beslenecekse (`yaz`) `3.5` yazılması iyi olur → `dosyaya yaz` her zaman **evrensel** (`3.5`), ekrana yazma Türkçe. Onay istiyorum.

## D-21 Bölme
`30 / 20` Python'da `1.5`, C'de `1`. İnsan dili `1,5`. Önerim `/` → Ondalık. Tam bölüm gerekiyorsa `//`. Alternatif: `/` iki tam sayıda tam bölüm. Onay istiyorum.

## D-24 Soru eki uyumu
`büyük mi?` hata mı, kabul mü? Önerim hata + düzeltme; "doğru Türkçe" ilkesine uygun, ek maliyet küçük. Alternatif: serbest (4 biçim kabul).

## Çözülmemiş araştırmalar (Aşama 1'de ölçülecek)
1. Cranelift + `cc` ile hello world nesnesi/bağlama zinciri (varsayım: çalışır).
2. `inkwell 0.11` ↔ sistem LLVM 21/22 eşleşmesi (varsayım: `llvm-sys 231` LLVM 23.1 ister → eşleşmez; LLVM sonraya).
3. Çok hecelilerde ünsüz yumuşaması istisna listesinin yeterliliği (≲150 sözcük başlangıç).
4. REPL: JIT mi, derle-çalıştır mı (Aşama 4).
