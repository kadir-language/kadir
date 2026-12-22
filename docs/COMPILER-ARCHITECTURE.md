# Derleyici Mimarisi

## 1. Boru hattı
```text
program.ak
  │ Kaynak okuyucu   (UTF-8 doğrula, NFC, SourceMap: dosya→satır tabloları)
  ▼
Lexer              ── Token{tür, span}  (elle yazılmış, bağlamsız, cümle sınırlarını bilir)
  ▼
Parser             ── Cümle bölme → kalıp sınıflandırma → AST (ekler HAM: Word{yüzey, span})
  ▼
KADİR AST          ── her düğüm kendi anlamını taşır: Tanım, Güncelle, Yazdır, Koşul, Tekrar…
  ▼
Çözümleyici        ── Türkçe ek motoru (kadir-morphology) + kapsam: Word → (DeğişkenKimliği, durum)
  ▼
Tip + akış denetimi── TAST (tipli, çözümlenmiş, düşük seviyede hâlâ "yapısal")
  ▼
KADİR IR           ── tipli, temel bloklu, açık retain/release, açık hata dalları
  ▼
Optimizer          ── IR → IR (sabit katlama, ölü kod, RC çiftleri, satır içi açma)
  ▼
Arka uç arayüzü    ── trait Backend { fn emit(&IrModule, &Target) -> ObjectFile }
  ├─ Cranelift (ilk)  ── .o
  ├─ LLVM (sonra, opsiyonel feature)
  └─ Wasm (ayrı, doğrudan IR'dan wasm-encoder ile) ⏳
  ▼
Bağlayıcı (cc/lld)  ── .o + libkadir_runtime.a → ELF/PE/Mach-O
```

### Senin diyagramından sapmam (gerekçeli)
Senin sıran: Lexer → **Ek motoru** → Parser. Bunu şöyle değiştirdim: **Parser → Çözümleyici(ek motoru)**.
**Neden:** Ek çözümü *kapsamı* (hangi adlar tanımlı) ve *tipi* bilmeden **bitemez** (`yaşı` belirsizliği). Lexer/Parser'ın sembol tablosu yoktur; ek motoru ayrıştırmadan önce çalıştırılırsa ya tahmin yapar ya da ayrıştırıcıya sembol tablosu sızar (bağlama duyarlı ayrıştırma). Çözüm: Parser yalnızca *kalıbın yapısını* (hangi konumda hangi ek **ailesi** beklenir, `Word` ham kalır) ve Çözümleyici *adı* çözer. Sorumluluk ayrımı korunur ve test edilebilir hâle gelir (kadir-morphology saf fonksiyonlar).

## 2. Crate yapısı (önerim: 13 yerine 8)
```text
crates/
  kadir-diagnostics   Span, SourceMap, Diagnostic{aşama, kod, mesaj_tr, öneri}, oluşturucu (ariadne arkasında)
  kadir-morphology    saf: türkçe_küçült, normalleştir, ileri_üret, çöz_adayları; data/istisnalar.tsv
  kadir-syntax        lexer + parser + AST   (hepsi bir arada: AST yalnız bunun çıktısı)
  kadir-sema          çözümleyici + tip + akış denetimi → TAST   (kadir-types birleşik)
  kadir-ir            IR veri yapıları, TAST→IR indirgeme, optimizer modülü, IR yazdırıcı
  kadir-codegen       Backend trait + cranelift modülü (+ ileride llvm, wasm)
  kadir-runtime       staticlib+rlib, extern "C" ABI, #![deny(unsafe_op_in_unsafe_fn)]
  kadir-cli           `kadir` ikilisi: çalıştır/derle/denetle/ir/asm/bilgi, bağlayıcı sürücüsü
tests/                entegrasyon (.ak + beklenen .txt çıktı), negatif (.ak + beklenen hata)
```
Eşleşme: istediğin `kadir-lexer, -parser, -ast` → `kadir-syntax` (modüller olarak ayrık); `-types, -semantics` → `kadir-sema`; `-optimizer` → `kadir-ir::opt`; `-stdlib` → şimdilik `kadir-runtime` (Rust'ta, C ABI), KADİR dilinde yazılmış stdlib ⏳ Aşama 4+. **Gerekçe:** Her ek crate derleme ve sürüm yönetimi yükü getirir; modül sınırı yeterlidir, ihtiyaç doğarsa bölünür. `kadir-morphology` ayrı kalır çünkü tamamen saftır, bağımsız test/fuzz edilir ve dilde en çok değişecek veri (istisna listesi) buradadır.

## 3. AST / TAST / IR
- **AST:** `enum Deyim { Tanım{ad,ifade}, Güncelle{..}, Yazdır{..}, Artır{..}, Koşul{kollar,değilse}, TekrarSayı, TekrarSürece, TekrarHer, İşTanımı, İşÇağrısı, Dene, DosyaOku… }`. Her düğüm `Span` taşır. AST → makine kodu **doğrudan yok**.
- **TAST:** AST + `Tür` + `DeğişkenKimliği`; ek çözümü tamam.
- **IR (KADİR IR):** SSA benzeri (blok parametreli, Cranelift/MLIR gibi), **tipli**: `i64, f64, bool, ptr(Metin), ptr(Liste[T])…`. Komutlar: `const, add_checked, call_rt, retain, release, br, cond_br, ret, err_check`. **Hedefe bağımsız:** işaretçi boyutu, ABI, çağrı kuralı yok; bunlar arka uçta. `kadir ir` komutu metin biçimini basar (insan okur, test değişmezi).
- Neden **kendi IR**: gramer ↔ makine kodu bağımsızlığı; üç arka uç (Cranelift/LLVM/Wasm) için tek sözleşme; RC ve hata dallarını *dil anlamıyla* ifade etme; Rust'ın kendi `MIR`→çoklu arka uç tasarımıyla aynı çizgi.

## 4. Hata raporlama
Her aşama `Result<_, Vec<Diagnostic>>`; çökme değil. `Diagnostic{aşama: Okuma|Sözcük|Ayrıştırma|Çözümleme|Tür|Akış|ÇalışmaZamanı…, kod: "K0123", span, mesaj, öneri}`. Birden çok hata biriktirilir (cümle sınırlarında senkron). Derleme zamanı mesajı: "3. satırda takıldım. …"; çalışma zamanı mesajı: aynı üslup + "(program.ak, 3. satır)" için **hata yeri tablosu** yürütülebilirde saklanır (küçük, `--hata-yeri=kapalı` ile kapanır).

## 5. Rust sürümü ve bağımlılıklar
Rust 1.100.1 (edition 2024), **MSRV'yi sabitle**. Zorunlu bağımlılıklar: `unicode-normalization`, `unicode-segmentation` (1.14.0, grafem kümeleri), `cranelift-codegen/-frontend/-module/-object` (aynı tam sürüm, `=0.139.x`), `target-lexicon`, `ariadne` (opsiyonel, arkasında kendi soyutlamamız). Her şeyin geri kalanı `std`. `cargo deny` (lisans/duyuru), `Cargo.lock` repoda.

## 6. İlk hedef ve kabul çıktısı
`kadir derle merhaba.ak -o merhaba` → `file merhaba` ⇒ `ELF 64-bit LSB … x86-64`; `readelf -d`/`ldd` ile gerçek bağımlılıklar ölçülür (yalnızca sistem kitaplıkları; Python/Rust/`kadir` yok) → çıktı çalıştırılır ve karşılaştırılır.
