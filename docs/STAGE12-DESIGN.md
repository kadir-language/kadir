# Aşama 12 — Modern Tür Sistemi ve İleri Dil Özellikleri (Teknik Tasarım)

**Tarih:** 2026-12-24  
**Durum:** 12A–12E ✅ Tamamlandı · 12F-A & 12F-B ✅ Tamamlandı · 12F-C..12F-E Onay Bekliyor  
**Hedef Platform:** Linux x86-64 (`x86_64-unknown-linux-gnu`)

---

## 1. Aşama 12 Genel Mimarisi

Aşama 12, KADİR'i Türkçe doğal söz dizimi kimliğini bozmadan modern, statik tipli, genel amaçlı bir programlama diline dönüştürmeyi hedefler. Tasarım 6 bağımlı alt aşamaya bölünmüştür:

```text
12A (Sabit / Değişken)
  └─▶ 12B (Enum / ADT)
        └─▶ 12C (Pattern Matching: eşle)
              └─▶ 12D (Seçenek[T] & Sonuç[T, H] — Parametrik ADT Çekirdeği)
                    ├─▶ 12E (Closure & Yüksek Dereceli İşler)
                    └─▶ 12F (Kullanıcı Tanımlı Generic & Özellik/Trait Planı)
```

Tüm yeni özellikler mevcut 8-crate boru hattından (`kadir-syntax` $\to$ `kadir-morphology` $\to$ `kadir-sema` $\to$ `kadir-ir` $\to$ `kadir-codegen` $\to$ `kadir-runtime`) geçer ve çalışma zamanında **sıfır yapay zekâ**, **RC + COW değer semantiği** ve **`KADIR_LEAK_CHECK=1` sıfır sızıntı** kuralını korur.

---

## 2. Alt Aşamalar ve Türkçe Sözdizimi (12A–12F)

### 12A — Sabit ve Değiştirilebilir Değerler
- **Mevcut durum:** `StmtKind::Define` (`AD İFADE olsun.`) ve `StmtKind::Update` (`AD artık İFADE olsun.`) AST'de zaten ayrıdır.
- **Önerilen sözdizimi:**
  ```kadir
  sabit pi 3.14159 olsun.
  değişken sayaç 0 olsun.
  toplam 10 olsun.          # Geriye dönük uyumlu (varsayılan: değiştirilebilir)
  artık sayaç 1 olsun.      # Geçerli
  # artık pi 3.0 olsun.     # Derleme hatası: "`pi` sabit olarak tanımlandı, değiştirilemez."
  ```
- **Semantik kurallar:**
  - `Binding` içine `is_const: bool` eklenir.
  - `sabit` olarak bağlanan bir ada `Update` (`artık`), `Adjust` (`artır`/`azalt`), `ListPush`/`ListRemove`/`ListSort`/`ListClear`, `IndexAssign` ve `RecordFieldUpdate` uygulanması `kadir-sema` aşamasında Türkçe hata ile engellenir.
  - İç içe bloklarda gölgeleme yasağı mevcut kuralla korunur; COW değeri başka bir `sabit` değişkene atandığında değer kopyalanır/paylaşılır ve orijinal değişkendeki değişiklik sabiti etkilemez.
- **IR / Backend / Runtime:** Değişiklik gerekmez; tüm denetim `kadir-syntax` ve `kadir-sema` içinde biter.

### 12B — Enum ve Cebirsel Veri Türleri (ADT)
- **Önerilen sözdizimi:**
  ```kadir
  durum TrafikIşığı:
      Kırmızı
      Sarı
      Yeşil
  tamamdır.

  durum Şekil:
      Daire(yarıçap: ondalıklı sayı)
      Dikdörtgen(en: ondalıklı sayı, boy: ondalıklı sayı)
      Nokta
  tamamdır.

  ışık, TrafikIşığı::Yeşil olsun.
  daire, Şekil::Daire(5.0) olsun.
  ```
- **Neden KADİR'a uygun?** `tür tanımla ... tamamdır.` kalıbıyla paralel olarak `durum Ad: ... tamamdır.` kalıbı blok sınırını korur; varyant alanları `ad: tür` biçiminde açık tiplidir ve `::` yerine istenirse `Şekil'in Daire(5.0)` alternatifi ileride değerlendirilebilir; ilk aşamada `Tür::Varyant` belirsizliksizdir.
- **ADT Bellek Modeli (`kadir-runtime`):**
  - `abi.rs` içine `TUR_DURUM = 7` eklenir.
  - `KadirDurum` yapısı `KadirBaslik { rc: u32, tur: u32 }` ile başlar:
    `{ rc, tur, type_id: u32, variant_tag: u16, payload_len: u16, payload_kinds: *const u8, payload: *mut u64 }`.
  - Her `ELEM_HEAP` alanı `kadir_nesne_retain` / `kadir_nesne_release` ile yönetilir; kopyalamada COW uygulanır ve `KADIR_LEAK_CHECK=1` altında tam sızıntı denetimi sağlanır.
- **IR & Cranelift:** `Ty::Enum(u32)` ve 3 komut: `EnumNew { dst, type_id, tag, args }`, `EnumTag { dst, src }`, `EnumField { dst, src, index }`.

### 12C — Pattern Matching (`eşle`)
- **Önerilen sözdizimi:**
  ```kadir
  şekil eşle:
      Şekil::Daire(r) => 3.14 * r * r sonucunu geri ver.
      Şekil::Dikdörtgen(e, b) => e * b sonucunu geri ver.
      Şekil::Nokta => 0.0 sonucunu geri ver.
  tamamdır.

  # Çok satırlı blok ve joker (_) / varsayılan (diğer):
  sayı eşle:
      0 => "sıfır" de.
      1 => "bir" de.
      _ => "diğer" de.
  tamamdır.
  ```
- **Semantik ve Exhaustiveness (Eksik Durum) Denetimi:**
  - `kadir-sema`, `enum` eşlemelerinde tüm `variant_tag` değerlerinin kapsanıp kapsanmadığını veya `_` joker kolu bulunup bulunmadığını denetler. Eksik varyant varsa: `"Bu eşlemede şu durumlar eksik: Şekil::Nokta."` hatası verilir.
  - `_` sonrasında gelen veya aynı sabit/varyantı tekrarlayan ulaşılamayan kollar uyarı/hata olarak raporlanır.
  - İç içe desenler (ör. `Seçenek::Var(Şekil::Daire(r))`) karar ağacına indirgenir; bağlanan değişkenler (`r`, `e`, `b`) yeni alt kapsamda tanımlanır.
- **Derleme Yöntemi (IR & Cranelift):**
  - `kadir-ir/src/lower.rs` içinde `eşle` ifadeleri karar ağacına dönüştürülür: `EnumTag` / değer karşılaştırmalarıyla `Switch` / `CondBr` zinciri + `EnumField` ile veri çıkarma. Yeni karmaşık IR komutu gerekmez.

### 12D — `Seçenek[T]` (Option) ve `Sonuç[T, H]` (Result)
- **Uzun Vadeli Generic Temelli Tasarım:**
  - Özel amaçlı yamalı tipler yerine `kadir-sema::Ty` içine **parametrik enum** temeli (`GenericParam(u16)`, `AppliedEnum { def_id, args: Vec<Ty> }`) eklenir.
  - `Seçenek[T]` (`Var(değer: T)`, `Yok`) ve `Sonuç[T, H]` (`Başarılı(değer: T)`, `Başarısız(hata: H)`) bu mekanizmanın ilk yerleşik örnekleridir; somut tür argümanlarıyla monomorphize edilerek `kadir-ir::Ty::Enum(concrete_id)`'e indirgenir.
- **Mevcut `şunu dene ... bir hata çıkarsa` ile Bütünleşme:**
  - `şunu dene` beklenmedik çalışma zamanı tuzaklarını (sıfıra bölme, taşma, G/Ç hatası) yakalamaya devam eder.
  - `Sonuç[T, H]` ise beklenen iş mantığı ve API hatalarını tip güvenli biçimde taşır; `eşle` ile zorunlu olarak ele alınır veya ileride `hata varsa ilet` kalıbıyla üst işleve yayılır.
  - `yok` değeri yalnızca dönüş değeri olmayan işlerin sonucu olarak kalır; "değer olabilir veya olmayabilir" durumları `Seçenek[T]` ile modellenir.

### 12E — Closure ve Yüksek Dereceli İşler (✅ Tamamlandı)
- **Gerçekleşen sözdizimi:**
  ```kadir
  iki_katı bir iş olarak x tam sayı alıp x * 2 sonucunu veren iş olsun.
  kısa (x tam sayı alıp x + 1) olsun.
  süzgeç bir iş olarak x tam sayı alıp:
      x 10'dan büyük sonucunu geri ver.
  tamamdır.
  sayılar'ı (x alıp x 2'den büyük) ile süz, sonucu büyükler olarak aklında tut.
  büyükler'i (x alıp x * 10) ile dönüştür, sonucu onluklar olarak aklında tut.
  onluklar'ı 0 başlangıcıyla topla işi ile katla, sonucu toplam olarak aklında tut.
  ```
- **Tür, Sahiplik ve Bellek Modeli:**
  - `kadir-sema`: `Ty::Is { params: Vec<Ty>, ret: Option<Box<Ty>> }`.
  - `kadir-ir`: `Ty::Func` (kullanıcıya ait RC yönetimli closure tutamacı), `Ty::EnvPtr` (closure gövdesinin gizli ilk ortam parametresi), `FuncSig { params: Vec<Ty>, ret: Option<Ty> }`.
  - **Değer üzerinden yakalama:** `KadirKapama` (`TUR_KAPAMA = 8`, `40` bayt: `{ rc, tur, fn_ptr, _pad/env_len, env_kinds, env_vals }`) yakalanan `ELEM_HEAP` nesnelerini `kadir_kapama_yeni` içinde bir kez `retain` eder; `kadir_nesne_release` bırakma anında `kapama_release_ic` ile temizler.
  - Closure içinden yakalanan dış değişken değiştirilemez (`K0395`); dışarıdaki `artık` güncellemeleri closure'ın kopyasını etkilemez.
  - İsimli işler `AD işi` ile sıfır-yakalamalı `KadirKapama` sarıcısı üzerinden birinci sınıf değer olarak aktarılır.
- **IR & Cranelift:** `ClosureNew`, `ClosureEnvGet`, `CallIndirect` (Cranelift'te `(env_ptr, arg0, arg1, ...) -> R` ABI imzası); `süz`, `dönüştür`, `katla` eager çalışır. (Ayrıntılar: [STAGE12E-DESIGN.md](STAGE12E-DESIGN.md))

### 12F — Generic ve Özellik (Trait) Mimarisi Planı
- **Bağımlılık Sırası:**
  1. **12D:** Parametrik `AppliedEnum` çekirdeği (`Seçenek[T]`, `Sonuç[T, H]`) ve monomorphization önbelleği.
  2. **12F-1:** Kullanıcı tanımlı generic `durum` ve `tür` (kayıt) tanımları + generic işlerde açık tür parametreleri (`iş[T]`). Özyinelemeli generic sonsuz genişleme sınırı (mevcut `InstState` derinlik/tekrar koruması genişletilir).
  3. **12F-2:** `özellik` (Trait/Interface) sözleşmeleri ve tür kısıtları (`T: Yazdırılabilir + Karşılaştırılabilir`).
- **Neden 12F ayrı?** Trait çözümü (`vtable` veya statik sözlük geçişi) ve kısıt denetimi, 12A–12E tamamlanmadan eklendiğinde tür çıkarıcısını gereksiz karmaşıklaştırır. Önce 12D ile parametrik monomorphization çekirdeği oturtulacaktır.

---

## 3. Derleyici Bileşenlerine Etki Özeti

| Bileşen | Değişiklikler |
|---|---|
| `kadir-syntax` (`lexer.rs`, `ast.rs`, `parser.rs`) | `sabit`/`değişken`, `durum`, `eşle`, `=>`, `_`, anonim iş/closure AST düğümleri. |
| `kadir-morphology` | Yeni sözcüklerde ek/soru uyumu ve kapsamlı testler. |
| `kadir-sema` (`lib.rs`) | `Binding::is_const`, `EnumSchema`, exhaustiveness & reachability denetimi, `AppliedEnum` monomorphization, closure yakalama analizi. |
| `kadir-ir` (`lib.rs`, `lower.rs`, `verify.rs`) | `Ty::Enum`, `Ty::Func`, `Ty::EnvPtr`, `FuncSig`, `EnumNew/Tag/Field`, `ClosureNew`, `ClosureEnvGet`, `CallIndirect` ve doğrulayıcı kuralları. |
| `kadir-codegen` (`cranelift.rs`) | `Enum*` ve `Closure*` C ABI/dolaylı çağrı kod üretimi. |
| `kadir-runtime` (`abi.rs`, yeni `durum.rs`, `kapama.rs`) | `TUR_DURUM`, `TUR_KAPAMA`, RC+COW release/retain dalları. |

---

## 4. Önerilen Uygulama Sırası, Kabul Kriterleri ve Riskler

1. **Sıra:** `12A` (1 sprint) $\to$ `12B` $\to$ `12C` $\to$ `12D` $\to$ `12E` $\to$ `12F`.
2. **Her alt aşama için zorunlu kabul kriteri:**
   - Tasarım $\to$ sözdizimi/semantik $\to$ Türkçe hata mesajları $\to$ birim + negatif + entegrasyon ELF testleri $\to$ `cargo fmt`, `clippy`, varsayılan paralellikte `cargo test --workspace` $\to$ `KADIR_LEAK_CHECK=1` sıfır sızıntı $\to$ İngilizce/Türkçe web dokümantasyonunun (`site/src/content/docs/`) güncellenmesi.
3. **Geriye dönük uyumluluk ve riskler:**
   - `olsun.` varsayılan olarak değiştirilebilir kalacağı için mevcut tüm `.ak` örnekleri (`25/25`) ve `124/124` test bozulmaz.
   - Özyinelemeli ADT'ler (ör. `ListeDüğümü` içinde `Seçenek[ListeDüğümü]`) sınırsız değer kopyalaması yerine heap işaretçisi (`KadirDurum`) üzerinden temsil edildiği için sonsuz boyut hatası oluşmaz; ancak döngüsel referans yasağı korunur.
