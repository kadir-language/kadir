# Aşama 12E — Closure ve Yüksek Dereceli İşler (Teknik Tasarım — Revizyon 2)

> **Durum:** Uygulandı · Doğrulandı (Linux x86-64 Native ELF + `KADIR_LEAK_CHECK=1`)  
> **Kapsam:** Yalnızca Linux x86-64 native hedefi (Wasm closure kod üretimi ve Aşama 12F genel tür/trait özellikleri kapsam dışıdır).

**Tarih:** 2026-12-24  
**Durum:** Tasarım Revizyonu (Uygulama İçin Onay Bekliyor — Kodlama Başlamadı)  
**Hedef Platform:** Linux x86-64 (`x86_64-unknown-linux-gnu`)

---

## 1. Closure ABI ve Runtime Temsili (`KadirKapama`)

### 1.1 Kesin Bellek Düzeni (`#[repr(C)]`)
`crates/kadir-runtime/src/abi.rs` içine `pub const TUR_KAPAMA: u32 = 8;` eklenir (mevcut `TUR_METIN = 1` .. `TUR_DURUM = 7` ile uyumludur).  
`crates/kadir-runtime/src/kapama.rs` içindeki `KadirKapama` yapısı, diğer tüm heap nesneleri gibi `KadirBaslik` (`rc` @ 0, `tur` @ 4) ile başlar ve C ABI uyumlu olarak hizalanır:

| Alan | Tür | Boyut | Offset | Açıklama |
|---|---|---|---|---|
| `rc` | `u32` | 4 | `0` | Referans sayacı (`KadirBaslik.rc`) |
| `tur` | `u32` | 4 | `4` | Tür etiketi: `TUR_KAPAMA` (`8`) |
| `fn_ptr` | `*const c_void` | 8 | `8` | ELF içindeki gerçek makine kodu fonksiyon işaretçisi (`usize` yerine C ABI uyumlu işaretçi) |
| `env_len` | `u32` | 4 | `16` | Yakalanan değişken sayısı (`0` olabilir) |
| `_pad` | `u32` | 4 | `20` | 8-bayt hizalama dolgusu (açık padding) |
| `env_kinds` | `*mut u8` | 8 | `24` | Yakalama tür dizisi (`ELEM_TAM=0`, `ELEM_ONDALIK=1`, `ELEM_MANTIK=2`, `ELEM_HEAP=3`); `env_len == 0` ise `null` |
| `env_vals` | `*mut u64` | 8 | `32` | Yakalanan değerler dizisi (`u64` / bitcast `f64` / `u8`->`u64` / heap `*mut c_void`); `env_len == 0` ise `null` |

- **Toplam yapı boyutu:** `40` bayt, hizalama `8` bayt (`const _: () = assert!(size_of::<KadirKapama>() == 40);` ve `offset_of!` derleme zamanı kontrolleri `kapama.rs` ve `abi.rs` testlerine eklenecektir).
- **`fn_ptr` için neden `*const c_void`?** `usize` Rust'a özgü tam sayı türüyken `*const c_void` (veya `extern "C" fn` / `*const ()`) C FFI ve Cranelift `ptr` (`types::I64`) gösterimiyle birebir aynı ABI sınıfındadır.

### 1.2 `env_ptr` Sözleşmesi, `ClosureEnvGet` ve `CallIndirect`
- **Tek adres modeli:** `env_ptr`, doğrudan `KadirKapama` nesnesinin **başlangıç adresidir** (`*const KadirKapama`). Ayrı bir ortam nesnesi tahsis edilmez.
- **`ClosureNew` içinde `func_idx` $\to$ `fn_ptr` dönüşümü:**
  - `kadir-codegen/src/cranelift.rs`, her IR fonksiyonunu (`user_funcs[func_idx]`) `ObjectModule` içinde bir `FuncId` olarak bildirir (`obj.declare_function(...)`).
  - `ClosureNew { dst, func_idx, .. }` üretilirken `let fref = obj.declare_func_in_func(user_funcs[*func_idx].0, b.func);` ile `FuncRef` alınır ve `let fn_addr = b.ins().func_addr(ptr, fref);` komutuyla ELF içindeki gerçek fonksiyon adresi (relocation üzerinden) elde edilip `kadir_kapama_yeni(fn_addr, len, kinds_ptr, vals_ptr)` çağrısına verilir.
- **Cranelift Dolaylı Çağrı İmzası (`CallIndirect`):**
  - Her closure gövdesi ve birinci sınıf iş sarıcısı (bkz. §2.2), Cranelift'te gizli ilk parametre olarak `env_ptr: ptr` alacak şekilde derlenir:  
    `(env_ptr: ptr, p0: T0, p1: T1, ...) -> R` (çağrı kuralı: platform `CallConv`, Linux x86-64 System V).
  - `CallIndirect { dst, callee, args, ret_ty }` yürütülürken:
    1. `callee` (`*const KadirKapama`) üzerinden `offset 8`'deki `fn_ptr` yüklenir: `b.ins().load(ptr, MemFlagsData::new(), callee, 8)`.
    2. Çağrı argüman listesi `[callee, arg0, arg1, ...]` olarak kurulur (yani `env_ptr = callee`).
    3. `b.ins().call_indirect(sig_ref, fn_ptr, &call_args)` çağrılır.
    4. Dönüş değeri `dst`'ye yazılır (dönüş türü `None` ise `dst` yoktur); ardından **standart hata kontrolü (`emit_check_err()`)** çalıştırılır (çünkü closure gövdesi çalışma zamanı hatası üretebilir).
- **`ClosureEnvGet { dst, index, ty }`:**
  - Yalnızca closure gövdesinin gizli ilk yerel/parametresi olan `env_ptr` (`callee`) üzerinden çalışır:
    1. `env_ptr` + `offset 32` (`env_vals` işaretçisi) yüklenir: `vals_ptr = load(ptr, env_ptr, 32)`.
    2. `vals_ptr` + `index * 8` adresinden ham `u64` okunur: `raw = load(I64, vals_ptr, (index * 8) as i32)`.
    3. `from_u64(raw, ty)` ile hedef IR türüne çevrilir (`I64`, `F64`, `I8` veya `ptr`).
    4. `ty.is_heap()` ise okunan değer `kadir_nesne_retain` ile sahipliğe alınır mı? **Kural:** `ClosureEnvGet` ham okuma yapar; `lower.rs` bu değeri yerel değişkene veya ifadeye bağlarken standart `Retain` / `release_if_heap` kuralını uygular (mevcut `RecordGet` / `EnumField` sözleşmesiyle aynıdır, çift retain önlenir).

---

## 2. Tür Sistemi ve Birinci Sınıf İşler (Tekleştirilmiş Model)

### 2.1 Tüm Katmanlarda Tek Tür Gösterimi
Karışıklığı önlemek için `Ty::Closure` ayrı bir tür olarak tanımlanmaz; tüm katmanlarda tek model kullanılır:

| Katman | Gösterim | Açıklama |
|---|---|---|
| **AST (`kadir-syntax`)** | `TypeExpr::Func { params: Vec<TypeExpr>, ret: Box<TypeExpr> }`, `ExprKind::Closure { ... }`, `ExprKind::FuncRef(Ident)` | Tür ifadesi ve değer ifadesi |
| **Sema (`kadir-sema`)** | `Ty::Is { params: Vec<Ty>, ret: Option<Box<Ty>> }` | Hem anonim closure hem birinci sınıf iş değeri |
| **IR (`kadir-ir`)** | `Ty::Func` (tek heap işaretçisi türü; Cranelift `ptr` = `I64`) + `FuncSig { params: Vec<Ty>, ret: Option<Ty> }` | `CallIndirect` üzerinde tam imza taşır |
| **Runtime (`kadir-runtime`)** | `*mut KadirKapama` (`TUR_KAPAMA = 8`) | Hem yakalamalı closure hem yakalamasız / isimli iş sarıcısı |

### 2.2 İsimli KADİR Fonksiyonları ve İlk Sürüm Sınırları
- **Karar:** İsimli KADİR fonksiyonları (`topla diye bir iş oluştur: ... tamamdır.`) da birinci sınıf değer olarak **aktarılabilir**!
  - Nasıl? Bir isimli fonksiyon yalnızca tekil somut imzayla değer olarak bağlandığında (ör. `f, topla işi olsun.` veya `dönüştür` parametresi olarak `topla` verildiğinde), derleyici sıfır-yakalamalı bir `KadirKapama` (`env_len = 0`) sarıcısı üretir (sarıcı gizli `env_ptr`'yi yoksayıp gerçek fonksiyonu çağırır).
  - Mevcut doğrudan çağrı (`topla işini 10 ve 20 ile yap`) değişmeden doğrudan `Inst::Call` olarak kalır (sıfır ek yük).
  - Polimorfik / monomorphize edilmemiş bir iş, hedef parametre türleri bilinmeden bağlanamaz (`K0392`: tür çıkarımı yetersizse açık tür bildirimi istenir).
- **İlk sürümde kapsam dışı bırakılanlar:**
  - İş değerlerinin karşılaştırılması (`f1 f2'ye eşit mi?` $\to$ derleme hatası `K0393`: iş değerleri karşılaştırılamaz).
  - İş değerlerinin `de.` ile yazdırılması (`K0394`) ve JSON'a çevrilmesi (derleme hatası).

---

## 3. Yakalama, RC+COW Sahipliği ve IR Verifier Kuralları

### 3.1 Deterministik Yakalama Sırası ve Tekilleştirme
- Closure gövdesi taranırken dış kapsamdan okunan her değişken **kaynak koddaki ilk görünüm sırasıyla** (`Vec<VarId>` + `HashSet<VarId>`) toplanır.
- Aynı dış değişken gövde içinde 3 kez okunsa bile yakalama listesinde **yalnızca 1 kez** yer alır ve tek `ClosureEnvGet` indeksiyle paylaşılır.

### 3.2 Her İşlemde Kesin Retain/Release ve Sahiplik Akışı
1. **Closure oluşturma (`ClosureNew`):** `captures` içindeki her `ELEM_HEAP` nesnesi için `kadir_kapama_yeni` içinde `kadir_nesne_retain` çağrılır (`rc += 1`). Oluşturulan `KadirKapama` nesnesi `rc = 1` ile başlar.
2. **Değişkene atama (`Define` / `Update`):** `store_local` sonrası `heap_scopes`'a kaydedilir; `Update` varsa eski closure `ReleaseLocal` ile bırakılır (`rc == 1` ise `kapama_release_ic` tüm yakalanan heap öğelerini serbest bırakır).
3. **Başka işe parametre olarak verme:** `Expr(Var(f))` `Retain` eder (`rc: 1 -> 2`). Çağrılan iş içinde parametre yerel yuvaya alınır; iş bittiğinde `release_top_scope` çağrılıp `rc: 2 -> 1` yapılır.
4. **Closure'ı işten döndürme (`geri ver`):** Dönüş ifadesi `Retain` ile döner (`rc += 1`), çağıran işin yerel değişkenleri `release_scopes_down_to(0)` ile bırakılır (`rc` en az `1` kalır), çağıran taraf dönen `KadirKapama` sahibi olur.
5. **Liste veya kayıt alanında saklama:** `ELEM_HEAP` (`3`) olarak saklanır. `kadir_liste_ekle` / `kadir_kayit_alan_yaz` içinde `kadir_nesne_retain` çağrılır; liste/kayıt serbest bırakıldığında `kadir_nesne_release` otomatik olarak `kapama_release_ic`'yi tetikler.
6. **İç içe closure oluşturma:** Dış closure içteki closure tarafından yakalanırsa, dış `KadirKapama` iç `KadirKapama`'nın `env_vals` dizisine `ELEM_HEAP` olarak `retain` edilerek girer. İç kapama serbest bırakıldığında dış kapamayı da release eder.
7. **Closure değişkenini başka closure ile değiştirme (`artık f ... olsun.`):** `store_local` önce eski `f` üzerinde `ReleaseLocal` çalıştırır, sonra yeni closure'ı `Store` eder.
8. **Erken dönüş (`geri ver`), `döngüden çık`, `sonrakine geç` ve `şunu dene` hata yolu:** Tüm yerel closure değişkenleri ve `ClosureEnvGet` ile yüklenip yerel değişkene atanan heap değerleri `heap_scopes` yığınındadır. `lower.rs` içindeki `release_scopes_down_to(...)` bu yolların her birinde kapsamları sondan başa release eder (`KADIR_LEAK_CHECK=1` sıfır sızıntı).

### 3.3 IR Verifier Kuralları (`crates/kadir-ir/src/verify.rs`)
`verify.rs` aşağıdakilerin tamamını reddetmelidir:
- `ClosureNew`:
  - `func_idx >= m.funcs.len()` ise hata.
  - `capture_kinds.len() != captures.len()` ise hata.
  - Hedef fonksiyonun ilk parametresi `Ty::Func` (gizli `env_ptr`) değilse hata.
  - `captures[i]` yazmacı tanımlı değilse veya `capture_kinds[i]` ile yazmaç türü (`ELEM_TAM`/`ONDALIK`/`MANTIK`/`HEAP`) uyuşmuyorsa hata.
- `ClosureEnvGet`:
  - Yalnızca closure gövdesinde (ilk parametresi `env_ptr` olan fonksiyonda) kullanılabilir; `index >= closure_env_len` ise sınır dışı hatası.
  - Okunan `ty`, yakalama listesindeki `i`-inci değişkenin gerçek IR türüyle birebir eşleşmiyorsa tür uyuşmazlığı hatası.
- `CallIndirect`:
  - `callee` tanımlı değilse veya türü `Ty::Func` değilse hata.
  - `args` sayısı/türleri `CallIndirect` imzasıyla eşleşmiyorsa veya tanımlı değilse hata.
  - `ret_ty` ve `dst` varlığı uyuşmuyorsa hata.

---

## 4. Döngüsel Referans Güvenliği (D-28 Uzantısı)

### 4.1 Kritik Senaryo Analizi: Liste / Kayıt + Closure
**Senaryo:**
```kadir
liste [1, 2] olsun.
f bir iş olarak x tam sayı alıp liste'nin eleman sayısı + x sonucunu veren iş olsun.
# Şimdi dışarıdaki kod `liste` içine bir şey veya closure listesine `f` eklemeye çalışıyor:
```
1. **Durum A (`liste`'nin kendisi `Tam` listesi):** Tip sistemi gereği `Tam` listesine `KadirKapama` eklenemez (statik tip koruması).
2. **Durum B (Heterojen/iç içe kayıt veya closure listesi):** Varsayalım `kutu` kaydı hem `veriler: İş(...) listesi` hem `f` yakalamasını tutsun:
   - `f` oluşturulurken `kutu` değerle yakalanır (`kutu.rc: 1 -> 2`).
   - Ardından dışarıdaki kod `kutu`'nun `veriler` listesine `f`'yi eklemek isterse (`kutu'nun verilerine f ekle.`):
     - `kadir-runtime` (`kayit.rs` + `liste.rs`) **COW tekilleştirme** uygular: `kutu.rc == 2 > 1` olduğu için `kutu` **kopyalanır** (`kutu_yeni.rc = 1`), dış değişken `kutu` artık `kutu_yeni`'yi gösterir; `f`'nin yakaladığı `kutu` ise hâlâ eski `kutu`dur ve içinde `f` yoktur!
     - `f` dışarıdaki `kutu_yeni`'yi göremediği için `kutu_yeni -> f -> kutu` kenarı **asla döngü kapatamaz**.
3. **Değişmez Kurallar (D-28'in Closure Uzantısı):**
   - **(C1) Salt okunur yakalama:** Closure gövdesi yakalanan değişkeni güncelleyemez (`artık`, `ekle`, `çıkar`, alan güncelleme closure yakalamasında derleme hatası `K0395` verir).
   - **(C2) Tanım anı sıralaması (DAG):** `sabit f ... olsun.` ifadesi `f` henüz kapsamda tanımlı değilken çözümlenir; bu nedenle bir closure kendi adını veya henüz oluşturulmamış bir nesneyi yakalayamaz (recursive closure ilk sürümde **desteklenmez**; özyineleme için mevcut isimli `diye bir iş oluştur:` mekanizması kullanılır).
   - **(C3) Mutasyonda zorunlu COW:** Dışarıdaki herhangi bir liste/sözlük/kayıt değiştirilirken `rc > 1` ise mutlaka klonlanır; closure'ın içindeki kopya dokunulmaz kalır.
   - **Sonuç:** (C1)–(C3) altında `KadirKapama` nesne grafı her an kesin bir **DAG (yönlü döngüsüz graf)** olarak kalır; döngüsel referans matematiksel olarak oluşamaz.

---

## 5. `süz`, `dönüştür` ve `katla` Semantiği

İlk sürümde üç işlem de **eager (anında hesaplanan)** ve **girdiyi değiştirmeyen (immutable input)** liste işlemleri olarak tasarlanır (lazy iterator protokolü bu aşamaya eklenmez):

1. **`süz` (Filter) — `(Liste[T], (T -> Mantık)) -> Liste[T]`:**
   - Girdi listesini baştan sona (`0..n`) sırayla gezer; eleman sırasını korur.
   - Her eleman için predicate closure'ı çağırır; `doğru` dönenleri **yeni** bir `Liste[T]` içine ekler (girdi listesi değişmez).
   - Boş listede boş `Liste[T]` döndürür; tek elemanlı listede 0 veya 1 elemanlı yeni liste döndürür.
2. **`dönüştür` (Map) — `(Liste[T], (T -> U)) -> Liste[U]`:**
   - Girdi (`T`) ve çıktı (`U`) türleri farklı olabilir (ör. `tam sayı listesi` $\to$ `metin listesi`).
   - Her elemanı sırayla dönüştürüp **yeni** bir `Liste[U]` üretir. Boş listede boş `Liste[U]` döndürür.
3. **`katla` (Fold) — `(Liste[T], Acc, ((Acc, T) -> Acc)) -> Acc`:**
   - **Soldan sağa (`foldl`)** işler; başlangıç değeri (`Acc`) başlangıç akümülatörüdür.
   - **Boş listede:** Closure hiç çağrılmaz, doğrudan başlangıç değeri (`Acc`) döndürülür.
   - **Tek elemanlı listede:** Closure 1 kez `(başlangıç, eleman)` ile çağrılır.
4. **Yan etki ve hata yayılımı:**
   - Closure gövdesi `de.` veya `şunu dene` dışı yakalanmamış çalışma zamanı hatası (ör. sıfıra bölme) üretebilir.
   - Herhangi bir elemanda çalışma zamanı hatası oluşursa döngü **derhâl durur**, o ana kadar biriken geçici sonuç listesi/akümülatör serbest bırakılır (`KADIR_LEAK_CHECK=1` temiz) ve hata üst kapsam/hata yakalama bloğuna (`şunu dene`) iletilir.

---

## 6. Tekleştirilmiş Türkçe Gramer ve `->` Tokenı

### 6.1 İki Biçimin İlişkisi: Tam Biçim ve Kısaltılmış Argüman Biçimi
- **Resmî tam closure ifadesi:**  
  `bir iş olarak PARAM_LİSTESİ alıp İFADE sonucunu veren iş` (tek satırlı)  
  `bir iş olarak PARAM_LİSTESİ alıp: { DEYİM } tamamdır.` (çok satırlı blok)
- **Kısaltılmış koleksiyon içi biçim (`(x alıp ...)`):**  
  Ayrı bir closure türü değil, yalnızca `süz` / `dönüştür` / `katla` içinde parametre türleri listeden çıkarılabildiği için tür yazımının atlandığı **sözdizimsel kısaltmadır** (`bir iş olarak` ve `sonucunu veren iş` kelimelerinin bağlamdan düşmüş hâli). İstenirse tam biçim de koleksiyon işlemlerinde kullanılabilir; ayrıca değişkene atanırken `(x tam sayı alıp x * 2)` biçimi yerine açıkça okunaklı olan `bir iş olarak ...` biçimi standart kabul edilir.

### 6.2 EBNF Özeti ve `->` Tokenı
- **`->` tokenı:** `crates/kadir-syntax/src/lexer.rs` içinde `TokKind::Arrow` olarak **zaten mevcuttur** (`k -> v sözlüğü` için kullanılmaktadır). Yeni token eklenmesine gerek yoktur; `TypeExpr` ayrıştırıcısında `(T1, T2 -> R)` iş türü gösterimi mevcut `TokKind::Arrow` üzerinden ayrıştırılır.
```ebnf
iş_türü         = "(" [ tür { "," tür } ] "->" ( tür | "yok" ) ")" ;
closure_ifade   = "bir" "iş" "olarak" kapama_param "alıp"
                  ( ifade "sonucunu" "veren" "iş"
                  | ":" { deyim } "tamamdır" ) ;
kısa_kapama     = "(" kapama_param_kısa "alıp" ifade ")" ;
kapama_param    = AD tür { ("ve" | ",") AD tür } ;
kapama_param_kısa = AD { ("ve" | ",") AD } ;
süz_deyimi      = AD_BELİRTME ( closure_ifade | kısa_kapama | AD ) "ile" "süz" sonuc_tut ;
dönüştür_deyimi = AD_BELİRTME ( closure_ifade | kısa_kapama | AD ) "ile" "dönüştür" sonuc_tut ;
katla_deyimi    = AD_BELİRTME ifade "başlangıcıyla" ( closure_ifade | kısa_kapama | AD ) "ile" "katla" sonuc_tut ;
```
*(Not: Çok satırlı `closure_ifade`, `sabit f bir iş olarak x tam sayı alıp: ... tamamdır.` biçiminde yazıldığında bloğu kapatmak için tek `tamamdır.` kullanılır; cümle sonu noktası blok kapanışında `tamamdır.` ile gelir.)*

---

## 7. Eşzamanlılık (Aşama 16) ve C ABI Sınırı

- **Eşzamanlılık Uyarısı:** Aşama 16'da `eşzamanlı` görevlere geçildiğinde **yalnızca `KadirBaslik.rc` sayacını atomik yapmak thread-safe closure sağlamaz**. `KadirKapama`'nın yakaladığı tüm heap nesnelerinin (`Metin`, `Liste`, `Sözlük`, `Kayıt`, `Durum`, iç içe `KadirKapama`) ve bütün erişim/COW klonlama zincirinin de atomik RC ve veri yarışsız aktarım kurallarına (`Send`/paylaşım sınırı) uyması gerekir. Bu nedenle 12E tek iş parçacıklı kalır.
- **C ABI Sınırı:** İlk sürümde `KadirKapama` yalnızca KADİR içindeki `CallIndirect` ile çağrılır; harici C kütüphanelerine callback olarak geçirilmez.

---

## 8. Kabul Kriterleri ve Test Matrisi (12E Uygulama Aşaması İçin)

*(Bu testler tasarım belgesindeki kabul hedefleridir; henüz uygulanmamış ve çalıştırılmamıştır.)*

1. **Yakalama yapmayan closure:** `env_len == 0`, ek ortam dizisi ayrılmaz, `KADIR_LEAK_CHECK=1` sıfır sızıntı.
2. **Skaler değer yakalama:** `Tam`, `Ondalık`, `Mantık` yakalanıp çağrıldığında doğru sonuç verir.
3. **Metin, liste, sözlük ve kayıt yakalama:** Yakalama sırasında `retain`, çıkışta `release` dengeli çalışır.
4. **Yakalama anındaki değerin korunması & dış mutasyon:** Dışarıdaki `artık x ...` veya `listeye ... ekle.` sonrası closure eski yakalanan değeri korur.
5. **Closure içinde yakalanan değişkeni değiştirme engeli:** `K0395` derleme hatası verir.
6. **İç içe closure:** Dış closure'dan dönen iç closure her iki katmandan yakalanan değerleri korur ve sızıntısız temizlenir.
7. **Closure döndürme ve sonradan çağırma:** Üreten fonksiyon bittikten sonra dönen closure çağrılır; sarkan işaretçi oluşmaz.
8. **Parametre olarak verme & isimli iş aktarımı:** Hem anonim closure hem isimli KADİR işi başka işe geçirilir.
9. **Liste ve kayıt içinde saklama:** `(tam sayı -> tam sayı) listesi` ve kayıt alanı içinde saklanır, çağrılır, sızıntısız serbest bırakılır.
10. **`süz`, `dönüştür`, `katla`:** Normal liste, boş liste (sırasıyla boş liste / boş liste / başlangıç değeri), tek elemanlı liste ve büyük listede sıra korunur, girdi listesi değişmez.
11. **Hata yolları ve erken dönüş:** Closure içinden `geri ver` ve `süz`/`dönüştür`/`katla` sırasında sıfıra bölme (`şunu dene`) çalıştığında sızıntı olmaz (`KADIR_LEAK_CHECK=1`).
12. **Döngüsel referans girişimleri:** Kendini yakalama (`K0300`) reddedilir; liste/kayıt yakalayan closure'ın dış mutasyonla COW üzerinden ayrıldığı ve `KADIR_LEAK_CHECK=1` altında sızıntısız bittiği doğrulanır.
13. **Yanlış fonksiyon parametre/dönüş türü:** Tür uyumsuzluğunda açık Türkçe derleme hatası verilir.
14. **`KADIR_LEAK_CHECK=1`:** Tüm olumlu ve hata yolu senaryolarında çıkışta `0` canlı heap nesnesi doğrulanır.

---

## 9. Dokümantasyon Planı

- Repo belgeleri: `docs/LANGUAGE-GUIDE.md`, `docs/GRAMMAR.md`, `docs/TYPE-SYSTEM.md`, `docs/MEMORY-MODEL.md`.
- Web sitesi (`site/src/content/docs/`): EN `docs/language-guide/functions.md` & `docs/compiler/memory-model.md`; TR `tr/docs/language-guide/functions.md` & `tr/docs/compiler/memory-model.md`.
