# Aşama 12E — Closure ve Yüksek Dereceli İşler (Teknik Tasarım)

**Tarih:** 2026-12-24  
**Durum:** Tasarım Aşamasında (Uygulama İçin Onay Bekliyor — Henüz Kodlama Başlamadı)  
**Hedef Platform:** Linux x86-64 (`x86_64-unknown-linux-gnu`)

---

## 1. Tasarım Amacı ve Kapsam Sınırı

Aşama 12E, KADİR'de işlerin (fonksiyonların) **birinci sınıf değer** olarak kullanılmasını, anonim iş (closure) tanımlanabilmesini, dış kapsamdaki değerlerin güvenli biçimde yakalanabilmesini ve bunun üzerine `süz` (filter), `dönüştür` (map) ve `katla` (fold) işlemlerinin inşa edilmesini amaçlar.

Bu tasarım:
- Mevcut `MEMORY-MODEL.md` D-28 döngüsüzlük kanıtını ve `KADIR_LEAK_CHECK=1` sıfır sızıntı garantisini bozmaz.
- İlk sürümde yalnızca Linux x86-64 Cranelift native hedefini hedefler (Wasm desteği ertelenmiştir).
- Kullanıcı tanımlı generic işler (`iş[T]`) ve `özellik` (trait) kısıtları Aşama 12F kapsamında tutulur.

---

## A. Anonim İşler (Closure)

### A.1 Tek Satırlı ve Çok Satırlı Closure
- **Tek satırlı ifade closure:** Kısa dönüşümler ve süzme koşulları için tek bir ifade döndürür; `sonucunu geri ver.` yazmaya gerek kalmadan ifade değeri dönüş değeri olur.
- **Çok satırlı blok closure:** Birden fazla deyim, yerel değişken, `öyleyse:` koşulu, `eşle:` veya döngü içerebilir; standart KADİR blok kuralına uyarak `tamamdır.` ile kapanır ve değer döndürmek için `İFADE sonucunu geri ver.` kullanır.

### A.2 Parametreler, Dönüş Türü ve Değişkende Saklama
- Parametre türleri açıkça yazılır (`tam sayı`, `ondalıklı sayı`, `metin`, `mantıksal`, `<tür> listesi`, `Seçenek[T]`, kayıt veya `durum`) ya da `süz`/`dönüştür`/`katla` bağlamında liste eleman türünden çıkarılır.
- Dönüş türü `geri ver` yollarından çıkarılır veya çok satırlı imzada `-> <tür>` ile belirtilebilir; tüm dönüş yolları aynı türde olmalıdır.
- İsimsiz işler `sabit` veya `değişken` ile herhangi bir değişkene atanabilir (`değer olarak saklama`).

---

## B. Değer Yakalama (Capture by Value)

- **Yakalama modeli:** Closure oluşturulurken gövdesinde kullanılan ancak parametre veya yerel olmayan tüm dış değişkenler derleyici (`kadir-sema`) tarafından **yakalama listesi (`captures`)** olarak tespit edilir.
- **Değer üzerinden yakalama:** Dış değişkenin o anki değeri `KadirKapama` ortamına kopyalanır:
  - Skaler değerler (`Tam`, `Ondalık`, `Mantık`) doğrudan `u64` olarak kopyalanır.
  - Heap değerleri (`Metin`, `Liste`, `Sözlük`, `Kayıt`, `Durum`, iç içe `KadirKapama`) `kadir_nesne_retain` ile referans sayacı artırılarak yakalanır.
- **`sabit` ve `değişken` davranışı:** Hem `sabit` hem `değişken` (ve `olsun.` ile tanımlı) dış değişkenler yakalanabilir. Yakalama **yakalama anındaki değeri** dondurur.
- **RC + COW izolasyonu:** Yakalanan liste, sözlük, kayıt veya durum değeri RC paylaşımıyla alınır. Closure oluşturulduktan sonra dışarıda `artık liste ...` veya `listeye ... ekle.` yapıldığında COW kuralı gereği dış değişken kendi kopyasını ayırır; closure içindeki değer değişmez. Aynı şekilde closure içinde yakalanan kopya üzerinde yapılan herhangi bir COW işlemi dışarıdaki orijinal nesneyi etkilemez.

---

## C. İşlerin Değer Olarak Kullanılması

- **Tür gösterimi:** `Ty::Func { params: Vec<Ty>, ret: Box<Ty> }` (`kadir-sema` ve `kadir-ir` içinde `Ty::Closure` / `Ty::Func`).
- **Uyumluluk denetimi:** İki iş türü yalnızca parametre sayısı, her parametrenin türü ve dönüş türü birebir eşleştiğinde uyumludur (nominal değil yapısal imza eşitliği).
- **Kullanım alanları:**
  1. **Yerel değişkende saklama:** `sabit f ... olsun.`
  2. **Başka bir işe parametre olarak verme:** `uygula diye bir iş oluştur: x tam sayı ve f (tam sayı -> tam sayı) işini al.`
  3. **Bir işten closure döndürme:** Dış değişkeni değerle yakalayan bir closure, onu oluşturan iş bittikten sonra da güvenle döndürülüp çağrılabilir.
  4. **Liste veya kayıt içinde saklama:** `Elem` türü `ELEM_HEAP` (`3`) olduğundan `(tam sayı -> tam sayı) listesi` veya kayıt alanı olarak `KadirListe` / `KadirKayit` içinde doğrudan taşınabilir (`kadir_nesne_retain`/`release` zinciri otomatik çalışır).

---

## D. Bellek Yönetimi (`KadirKapama`)

### D.1 Runtime Yapısı (`crates/kadir-runtime/src/kapama.rs`)
- `abi.rs` içine `pub const TUR_KAPAMA: u32 = 8;` eklenir.
- C ABI uyumlu `KadirKapama`:
  ```rust
  #[repr(C)]
  pub struct KadirKapama {
      pub rc: u32,             // offset 0 (KadirBaslik ile ortak)
      pub tur: u32,            // offset 4 (TUR_KAPAMA = 8)
      pub fn_ptr: usize,       // offset 8 (makine kodu adresi)
      pub env_len: u32,        // offset 16 (yakalanan değer sayısı)
      pub env_kinds: *mut u8,  // offset 24 (ELEM_TAM/ONDALIK/MANTIK/HEAP)
      pub env_vals: *mut u64,  // offset 32 (yakalanan değerler)
  }
  ```
- **RC retain/release:** `kadir_nesne_retain` başlık `rc`'sini artırır. `kadir_nesne_release`, `TUR_KAPAMA` gördüğünde `kapama_release_ic`'ye yönlendirir: `rc > 1` ise `rc -= 1; return;`; `rc == 1` ise `0..env_len` boyunca `env_kinds[i] == ELEM_HEAP` olan her `env_vals[i]` için `kadir_nesne_release` çağırır, `env_kinds`/`env_vals` dizilerini ve `KadirKapama` kutusunu serbest bırakır, `sayac_azalt()` yapar.
- **İç içe closure ve döndürme:** İçteki closure dıştakini veya yakalanan bir closure'ı kendi `env_vals` içine `ELEM_HEAP` olarak alır; serbest bırakma zincirleme ve deterministiktir.
- **Erken dönüş ve hata yolları (`şunu dene`):** `lower.rs` kapsam takibi (`heap_scopes`) closure nesnesini de diğer heap yerel değişkenleri gibi izler; erken `geri ver`, `döngüden çık` ve `ReturnErr` yollarında tüm canlı kapamalar serbest bırakılır (`KADIR_LEAK_CHECK=1` sıfır sızıntı).
- **Recursive closure ve döngüsel referans engeli:**
  - İsimsiz closure tanımlandığı `sabit f ... olsun.` satırında `f` henüz kapsamda tanımlı olmadığı için kendisini yakalayamaz (`K0300` / kendini yakalama yasağı).
  - Yakalanan ortam salt okunur ve değer kopyalı olduğu için bir `KadirKapama` sonradan mutasyonla kendisine işaretçi alamaz. Böylece **döngüsel referans oluşması imkânsızdır** ve RC eksiksiz kalır.

---

## E. IR ve Cranelift Kod Üretimi

- **Yeni IR yönergeleri (`kadir-ir`):**
  1. `ClosureNew { dst: Reg, func_idx: u32, capture_kinds: Vec<u8>, captures: Vec<Reg> }`:
     - `captures` boşsa `env_len = 0, env_kinds = null, env_vals = null` ile **ek ortam dizisi tahsisi yapılmaz**.
     - Yakalama varsa `kadir_kapama_yeni(fn_ptr, len, kinds_ptr, vals_ptr)` çağrılır; `kadir_kapama_yeni` `ELEM_HEAP` öğelerini `retain` eder.
  2. `CallIndirect { dst: Option<Reg>, callee: Reg, args: Vec<Reg>, ret_ty: Option<Ty> }`:
     - Üretilen her closure gövdesi Cranelift'te gizli ilk parametre `env_ptr: ptr` alacak şekilde derlenir (`(env_ptr, p0, p1, ...) -> ret`).
     - Çağrıda `callee` işaretçisinden `offset 8`'deki `fn_ptr` yüklenir ve `b.ins().call_indirect(sig_ref, fn_ptr, &[callee, arg0, ...])` ile doğrudan makine kodu çağrılır; ardından standart `emit_check_err()` çalışır.
  3. `ClosureEnvGet { dst: Reg, env: Reg, index: u32, ty: Ty }`:
     - Closure gövdesi içinde `env_ptr` üzerinden `env_vals[index]` değerini güvenli biçimde okur.
- **IR Verifier kuralları:**
  - `ClosureNew.func_idx` geçerli bir fonksiyon indeksine işaret etmeli ve o fonksiyonun ilk parametresi `env_ptr` olmalıdır.
  - `CallIndirect.callee` mutlaka `Ty::Func` türünde ve tanımlı olmalı; argüman sayısı/türleri ve dönüş türü imzayla eşleşmelidir.

---

## F. Türkçe Sözdizimi ve Yüksek Dereceli İşlemler

Mevcut `AD, İFADE olsun.` ve `tamamdır.` blok yapısıyla tam uyumlu doğal Türkçe kalıplar:

### F.1 Closure Tanımlama
```kadir
# Tek satırlı closure (açık parametreli):
sabit ikiyle_çarp bir iş olarak x tam sayı alıp x * 2 sonucunu veren iş olsun.

# Çok parametreli tek satırlı closure:
sabit topla bir iş olarak a ve b tam sayı alıp a + b sonucunu veren iş olsun.

# Çok satırlı blok closure:
sabit sınır_kontrol bir iş olarak x tam sayı alıp:
    x 10'dan büyük mü? öyleyse:
        doğru sonucunu geri ver.
    tamamdır.
    yanlış sonucunu geri ver.
tamamdır.
```

### F.2 Closure Çağırma
Mevcut iş çağrısı kalıbıyla birebir uyumlu:
```kadir
ikiyle_çarp işini 21 ile yap, sonucu sonuç olarak aklında tut.
```

### F.3 `süz` (Filter), `dönüştür` (Map) ve `katla` (Fold)
Closure altyapısı üzerine kurulan koleksiyon cümleleri:
```kadir
sayılar [1, 2, 3, 4, 5, 6] olsun.

# süz (filter): koşul closure'ı (T -> mantıksal)
çiftler, sayıları (x alıp x % 2 == 0) ile süz, sonucu olarak aklında tut.
# veya değişkendeki closure ile:
sayıları sınır_kontrol ile süz, sonucu büyükler olarak aklında tut.

# dönüştür (map): dönüşüm closure'ı (T -> U)
kareler, sayıları (x alıp x * x) ile dönüştür, sonucu olarak aklında tut.

# katla (fold): başlangıç değeri + birleştirici closure ((Acc, T) -> Acc)
toplam, sayıları 0 başlangıcıyla (acc ve x alıp acc + x) ile katla, sonucu olarak aklında tut.
```
*(Not: `süz`, `dönüştür`, `katla` içinde parametre türleri `sayılar` listesinin eleman türünden otomatik çıkarılır; kullanıcı her seferinde `tam sayı` yazmak zorunda kalmaz.)*

---

## G. Güvenlik ve Mimari Kısıt Sorularının Yanıtları

1. **İlk sürümde değer üzerinden yakalama kullanılmalı mı?**  
   **Evet.** Değer üzerinden yakalama (`capture by value` + RC/COW) `MEMORY-MODEL.md` D-28 döngüsüzlük kanıtını korur; referansla yakalamanın gerektireceği ömür (lifetime) analizi veya izleyici GC yükü olmadan sarkan işaretçi (dangling pointer) riskini sıfırlar.
2. **Yakalanan değişkenler değiştirilebilir mi?**  
   **Hayır (salt okunur kopya).** Dış değişkenin closure içinden mutasyona uğratılması hem paylaşılan değiştirilebilir durum (`Rc<RefCell<...>>` ihtiyacı ve döngü riski) doğurur hem de D-28 garantisini zayıflatır. İlk sürümde yakalanan değişkenler closure içinde yalnızca okunabilir (güncelleme `K0365` benzeri Türkçe hata verir). Durum biriktirmek için `katla` (fold) kullanılır.
3. **Closure dışarıya döndürülebilir mi?**  
   **Evet.** `KadirKapama` heap üzerinde RC ile yönetildiği ve tüm yakalanan değerleri kendi içinde tuttuğu için, bir closure kendisini oluşturan işten güvenle döndürülebilir.
4. **Thread-safe closure ihtiyacı ne zaman ele alınmalı?**  
   **Aşama 16 (Eşzamanlılık) sırasında.** Çok iş parçacıklı görevlere (`eşzamanlı`) geçildiğinde `KadirBaslik.rc` atomik seçeneği etkinleştirilecek ve yakalanan ortamın iş parçacığı güvenliği denetlenecektir; tek iş parçacıklı 12E aşamasında atomik olmayan RC korunur.
5. **C ABI sınırında closure aktarımı desteklenecek mi?**  
   **Hayır (ilk sürümde kapsam dışı).** Standart C fonksiyon işaretçileri `env_ptr` ortam bağlamı taşımaz; harici C/FFI geri çağrıları için trambolin veya `user_data` sözleşmesi gerektiğinden ilk sürümde yalnızca KADİR-içi `CallIndirect` desteklenecektir.

---

## H. Önerilen İngilizce ve Türkçe Dokümantasyon Yapısı

12E uygulandığında güncellenecek belgeler:
- `docs/LANGUAGE-GUIDE.md` (§24: Anonim İşler, Değer Yakalama, `süz` / `dönüştür` / `katla`).
- `docs/GRAMMAR.md` (`closure_tanımı`, `süz_deyimi`, `dönüştür_deyimi`, `katla_deyimi`).
- `docs/TYPE-SYSTEM.md` (`İş(T1, ...) -> R` fonksiyon türü ve yapısal imza eşitliği).
- `docs/MEMORY-MODEL.md` (`KadirKapama` / `TUR_KAPAMA = 8` ve yakalama anında COW izolasyonu).
- **Web sitesi (`site/src/content/docs/`):**
  - EN: `docs/language-guide/functions.md` içine *"Closures & Higher-Order Functions"* bölümü; `docs/compiler/memory-model.md` içine `KadirKapama` özeti.
  - TR: `tr/docs/language-guide/functions.md` içine *"Anonim İşler (Closure) ve Yüksek Dereceli İşler"* bölümü; `tr/docs/compiler/memory-model.md` içine `KadirKapama` özeti.
