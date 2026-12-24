# Aşama 12F — Kullanıcı Tanımlı Generics ve Özellikler (Traits) Teknik Tasarımı

> **Durum:** 12F-A & 12F-B ✅ Uygulandı · Doğrulandı (Linux x86-64 Native ELF + `KADIR_LEAK_CHECK=1`) · 12F-C..12F-E Onay Bekliyor  
> **Kapsam:** Yalnızca Linux x86-64 native hedefi (`x86_64-unknown-linux-gnu`); mevcut 12A–12E altyapısı korunarak genişletilir.

---

## 1. Mevcut Mimari İncelemesi (`master` Üzerinden)

Güncel `master` dalında **12D (`Seçenek[T]`, `Sonuç[T, H]`)** ve **12E (Closure / Yüksek Dereceli İşler)** sonrasında derleyicide şu altyapı halihazırda mevcuttur:

| Bileşen | Mevcut Yapı / Sembol | 12F Açısından Durumu |
|---|---|---|
| `kadir-syntax/src/ast.rs` | `TypeExpr::Applied { module, name, args }`, `TypeExpr::Func { params, ret }`, `RecordFieldDef` | Parametrik tür *kullanımı* (`Kutu[tam sayı]`) ayrıştırılabilir; ancak **kullanıcı tanımlı parametrik `tür[T]`**, **`durum[T]`**, **generic `iş[T]`** ve **`özellik` (trait) / `uygula`** AST düğümleri henüz yoktur. |
| `kadir-sema/src/lib.rs` | `GenericEnumTemplate`, `builtin_generic_enums()`, `FuncRegistry.generic_enums`, `mono_enums: HashMap<(u32, Vec<Ty>), u32>`, `mono_reverse: HashMap<u32, u32>`, `instantiate_generic_enum` | Yalnızca yerleşik `Seçenek[T]` ve `Sonuç[T, H]` şablonlarını tutar (`12D`). Kullanıcı tanımlı generic kayıt şablonu (`GenericRecordTemplate`) ve genel `durum` tanımı yoktur; ayrıca `GenericFieldTy` yalnızca doğrudan `Param(usize)` veya yerleşik temel türleri hedefler, iç içe `Applied` alanları/varyantları genel çözmez. |
| `kadir-sema/src/lib.rs` | `FuncDefInfo`, `InstState`, `instantiate_func(def, arg_tys, call_span)` | İsimli işler zaten çağrı yerindeki somut argüman türlerine göre (`(global_key, Vec<Ty>)`) **monomorphize** edilir ve 64 örnek sınırıyla (`K0348`) sonsuz polimorfik özyinelemeye karşı korunur. Ancak açık tür parametresi listesi (`iş[T]`), özellik kısıtları (`T: Kısıt`), ve argüman türlerinden çıkarılamayan dönüş türü (`Kutu[T]` üretimi) desteği yoktur. |
| `kadir-sema/src/lib.rs` | `Ty::Record(u32)`, `Ty::Enum(u32)`, `Ty::Is { params, ret }`, `ModuleScope` | Tüm somutlaşmış kayıt ve enum'lar düz `u32` kimliğine indirgenir. `ModuleScope` yalnızca yerel/dışa aktarılan somut kayıtları, enum'ları ve işleri tutar; parametrik tür şablonları ve özellik/uygulama tabloları modül sınırında henüz yoktur. |
| `kadir-ir/src/lib.rs` | `Ty::Record(u32)`, `Ty::Enum(u32)`, `Ty::Func`, `Ty::EnvPtr`, `FuncSig`, `RecordNew`, `EnumNew`, `ClosureNew`, `CallIndirect` | IR katmanı tamamen **somut (monomorphic)** türler üzerinden çalışır. 12F tüm generic ve trait çözümlerini `kadir-sema` içinde somut `Ty::Record(id)` / `Ty::Enum(id)` / monomorphic `Func` örneklerine indirgediği sürece IR ve Cranelift/Runtime ABI'si **hiç değişmeden** kullanılabilir. |

**Temel Mimari Karar:** 12F, mevcut çalışan `kadir-ir`, `kadir-codegen` (`cranelift.rs`) ve `kadir-runtime` (`KadirKayit`, `KadirDurum`, `KadirKapama`, RC+COW) altyapısını **sıfır ABI değişikliğiyle** korur. Tüm parametrik şablon çözümlemesi, tür çıkarımı, özellik kısıtı denetimi ve monomorphization `kadir-sema` içinde gerçekleşir; IR'a yalnızca somutlaştırılmış kayıtlar, enum'lar ve işler indirgenir.

---

## 2. Kullanıcı Tanımlı Parametrik Türler (`tür[T]` ve `durum[T]`)

### 2.1 KADİR Gramerine Uygun Türkçe Sözdizimi

Mevcut `AD diye bir tür tanımla:` ve `durum AD:` kalıpları köşeli parantezli tür parametresi listesiyle (`[T]`, `[T, H]`) genişletilir:

```kadir
// 1) Tek ve çok tür parametreli kayıt tanımı
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
    etiket metin türünde olsun.
tamamdır.

Çift[A, B] diye bir tür tanımla:
    ilk A türünde olsun.
    ikinci B türünde olsun.
tamamdır.

// 2) Parametrik enum (ADT) tanımı
durum SonucKutusu[T, H]:
    Dolu(değer: T)
    Hatalı(mesaj: H)
    Boş
tamamdır.

// 3) İç içe parametrik alanlar ve Seçenek/Sonuç kullanımı
DiziKutusu[eleman] diye bir tür tanımla:
    öğeler eleman listesi türünde olsun.
    varsayılan Seçenek[eleman] türünde olsun.
tamamdır.
```

- **Kullanım ve oluşturma:**
  - Kayıt oluşturma: `k1 diye bir Kutu[tam sayı] oluştur: değer 42 olsun. etiket "sayı" olsun. tamamdır.`
  - Tür çıkarımlı kayıt oluşturma (alanlardan tüm tür parametreleri çıkarılabiliyorsa): `k2 diye bir Kutu oluştur: değer "merhaba" olsun. etiket "yazı" olsun. tamamdır.`
  - Enum oluşturma: `s1 SonucKutusu[tam sayı, metin]::Dolu(10) olsun.` veya tekil çıkarım mümkünse `s2 SonucKutusu::Dolu(10) olsun.` (`H` belirsizse açık tür argümanı zorunlu, `K0382`).
- **Kapsam ve modüller:**
  - Tür parametreleri (`T`, `eleman`, `A`, `B`) yalnızca tanımlandıkları `tür[...]` veya `durum[...]` gövdesinin içinde görünür; dış kapsamdaki değişken/tür adlarını gölgeleyemez (`K0354` çakışma uyarısı/hatası).
  - Modüllerden dışa aktarma: mevcut `dışa aktar` söz dizimi şablon adını (`Kutu`, `SonucKutusu`) dışa aktarır; içe aktaran modül `modul::Kutu[tam sayı]` veya takma adla `m::Kutu[tam sayı]` biçiminde somutlaştırır.
- **Tür çıkarımı ve hata kodları:**
  - Bilinmeyen tür parametresi veya yanlış arity (`Kutu[tam sayı, metin]`): mevcut `K0353` / `K0382` çizgisinde açık Türkçe hata ("`Kutu` türü 1 tür parametresi bekliyor ama 2 verildi.").
  - Çıkarılamayan tür parametresi (ör. `SonucKutusu::Boş` veya `SonucKutusu::Dolu(10)` içinde `H`'nin bağlamdan bilinememesi): `K0383` ("`SonucKutusu` içindeki `H` tür parametresi çıkarılamadı; `SonucKutusu[tam sayı, metin]::Dolu(10)` yaz.").

---

## 3. Kullanıcı Tanımlı Genel İşler (`iş[T]`)

### 3.1 Sözdizimi ve Tür Çıkarımı Modeli

Mevcut KADİR işleri zaten parametresiz polimorfik gövde (`topla diye bir iş oluştur: a ve b sayıları al.`) destekler. 12F bunu **açık tür parametreleri** (`[T]`), **türlenmiş genel parametreler** (`T listesi`, `Kutu[T]`) ve **özellik kısıtlarıyla** (`T: Kısıt`) genişletir:

```kadir
// 1) Her türden değeri kutuya koyan genel iş
kutula[T] diye bir iş oluştur:
    x T değeri al.
    k diye bir Kutu[T] oluştur:
        değer x olsun.
        etiket "otomatik" olsun.
    tamamdır.
    k sonucunu geri ver.
tamamdır.

// 2) İki aynı tür değeri karşılaştıran genel iş
aynı_mı[T] diye bir iş oluştur:
    a T değeri ve b T değeri al.
    a b'ye eşit sonucunu geri ver.
tamamdır.

// 3) Listeyi aynı türden yeni listeye dönüştüren genel iş
kopyala_liste[T] diye bir iş oluştur:
    girdi T listesi al.
    girdi'yi (öğe alıp öğe) ile dönüştür, sonucu yeni_liste olarak aklında tut.
    yeni_liste sonucunu geri ver.
tamamdır.

// 4) Bir genel türü başka bir genel türe dönüştüren iş
kutudan_seceneğe[T] diye bir iş oluştur:
    k Kutu[T] değeri al.
    Seçenek[T]::Var(k'nin değer) sonucunu geri ver.
tamamdır.
```

### 3.2 Çözümleme Kuralları
- **Tür çıkarımı ve açık tür argümanları:**
  - `kutula işini 42 ile yap, sonucu k1 olarak aklında tut.` çağrısında `T = tam sayı` argümandan çıkarılır.
  - Yalnızca dönüş türünde geçen veya argümanlardan çıkarılamayan tür parametreleri için açık tür argümanı yazılır: `boş_kutu[tam sayı] işini yap, ...`
  - Hem açık tür argümanı hem argüman değeri verilmişse ikisinin tutarlılığı denetlenir (`T = tam sayı` iken `"metin"` verilirse açık Türkçe tür hatası).
- **Çoklu tür parametresi ve iç içe çağrılar:** `çiftle[A, B]` gibi işlerde `A` ve `B` bağımsız çözülür; bir genel iş kendi içinde başka genel işleri somutlaştırarak çağırabilir.
- **Modüller arası dışa aktarma:** Genel iş şablonu (`FuncDefInfo`) modülden dışa aktarılır; çağıran modül somut `arg_tys` ile `instantiate_func` tetikler ve somut monomorphic örnek `FuncRegistry.instances` önbelleğine yazılır.
- **İsimli iş / `AD işi` / closure ilişkisi:**
  - Genel iş doğrudan çağrıldığında (`kutula işini 42 ile yap`) mevcut `Inst::Call` ile monomorphize edilir.
  - Birinci sınıf değer olarak (`kutula işi` veya `kutula[tam sayı] işi`) aktarıldığında: hedef bağlam somut imza sağlıyorsa (ör. `dönüştür` içinde veya `(tam sayı -> Kutu[tam sayı])` parametresine verilirken) `T` çıkarılıp monomorphic `TFunc` + sıfır-yakalamalı `KadirKapama` sarıcısı üretilir; imza belirsizse mevcut `K0392` verilir.
- **Hata türleri ve recursive generic işler:**
  - `Sonuç[T, H]` veya `şunu dene` çalışma zamanı hatası genel iş gövdelerinde mevcut hata modeliyle aynı biçimde çalışır.
  - Recursive generic işlerde mevcut `InstState::Checking` + `K0347` (dönüş türü çıkarımı) ve `K0348` (sonsuz tür zinciri koruması; bkz. §5) uygulanır.

---

## 4. Özellik (Trait) ve Tür Kısıtları (`özellik` / `uygula`)

### 4.1 Türkçe Sözdizimi

```kadir
özellik Özetlenebilir:
    özetle diye bir iş: metin döndürsün.
tamamdır.

özellik Eşlenebilir:
    eş_mi diye bir iş: diğer kendi türünde alıp mantık döndürsün.
tamamdır.

// Bir türün özelliği uygulaması
Kutu[T] için Özetlenebilir özelliğini uygula (T: Özetlenebilir):
    özetle diye bir iş oluştur:
        değer_özeti kendisi'nin değer üzerinde özetle işini yap, sonucu s olarak aklında tut.
        "{kendisi'nin etiket}: {s}" sonucunu geri ver.
    tamamdır.
tamamdır.

// Tek ve çoklu özellik kısıtlı genel iş
yazdır_özet[T: Özetlenebilir + Eşlenebilir] diye bir iş oluştur:
    öğe T değeri al.
    öğe üzerinde özetle işini yap, sonucu m olarak aklında tut.
    m de.
tamamdır.
```

### 4.2 Çözümleme, Çakışma ve Modül Kuralları
- **Özellik tanımı ve metot imzaları:** Her `özellik` tanımı bir `TraitId` ve metot imza şablonları (`kendisi` alıcı parametresi + ek parametreler + dönüş türü) üretir.
- **Uygulama (`TraitImpl`):**
  - Eksik metot veya yanlış parametre/dönüş imzası derleme zamanında reddedilir (`K0401`: "`Özetlenebilir` özelliğinin `özetle` metodu eksik veya imzası uyuşmuyor.").
  - **Yetim (Orphan) kuralı ve modüller arası tutarlılık:** Bir `özellik` uygulaması yalnızca **özelliğin tanımlandığı modülde** veya **hedef türün tanımlandığı modülde** yazılabilir. Böylece iki farklı bağımlı modülün aynı `(Tür, Özellik)` çifti için birbirinden habersiz çakışan uygulama yazması engellenir.
  - **Çakışan uygulama engeli:** Aynı `(TürŞablonu/SomutTür, Özellik)` çifti için ikinci bir `uygula` bloğu `K0402` ("`Kutu` türü için `Özetlenebilir` özelliği zaten uygulanmış.") ile reddedilir.
- **Kısıt denetimi ve belirsiz metot çözümleme:**
  - `T: Özetlenebilir` kısıtlı genel iş çağrılırken somut `T` için ilgili `TraitImpl` aranır; yoksa `K0403` ("`tam sayı` türü `Özetlenebilir` özelliğini uygulamıyor.") verilir.
  - Birden fazla kısıttan aynı metot adı gelirse açık niteleme (`Özetlenebilir::özetle`) istenir veya `K0404` ("`özetle` metodu birden fazla özellikten geliyor; hangisini kastettiğini belirt.") verilir.

### 4.3 İlk Sürüm Kararı: Statik Dispatch vs. Gelişmiş Özellikler
- **Karar:** İlk sürüm (12F) yalnızca **statik dispatch (monomorphization)** kullanır. Her somut kısıtlı çağrıda `TraitImpl` metodu doğrudan somut `Inst::Call` olarak çözülür (sıfır çalışma zamanı vtable maliyeti, mevcut Cranelift ve RC+COW modeliyle %100 uyum).
- **Ertelenen gelişmiş özelliklerin yarar / maliyet / risk analizi:**

| Özellik | Yarar | Maliyet | Risk | 12F Kararı |
|---|---|---|---|---|
| **Trait object / Dinamik dispatch** (`dyn Özellik`) | Heterojen listeler (`Özetlenebilir listesi`) | Yeni fat-pointer ABI (`(data_ptr, vtable_ptr)`), `KadirBaslik` RC uyarlaması | RC+COW klonlama ve `vtable` ömür yönetimi hatası | **Ertelendi** |
| **Associated types** (`tür Öğe`) | Yineleyici/koleksiyon soyutlaması | Tip projeksiyonu (`T::Öğe`) ve normalizasyon motoru | Tip çıkarıcısında döngü ve karmaşıklık patlaması | **Ertelendi** |
| **Blanket implementation** (`her T için ...`) | Genel adaptörler | Tüm tür uzayında örtüşme (coherence) analizi | Çakışan impl tespiti zorlaşır, hata mesajları bulanıklaşır | **Ertelendi** |
| **Specialization** | Performans için özelleştirilmiş impl | Karmaşık öncelik sırası ve sağlamlık denetimi | Tip güvenliği ve unsoundness riski | **Ertelendi** |

---

## 5. Monomorphization Mimarisi

1. **Somut tür argümanı demeti ve kimlik:**
   - Parametrik türler `(TypeTemplateId, Vec<Ty>)` anahtarıyla `mono_records` / `mono_enums` önbelleklerinde tekilleştirilir ve benzersiz `RecordId(u32)` / `EnumId(u32)` alır.
   - Genel işler `(FuncGlobalKey, Vec<Ty>)` anahtarıyla `FuncRegistry.instances` içinde önbelleğe alınır; aynı somut demetle gelen tüm çağrılar (farklı modüllerden gelse bile) aynı `TFunc` indeksini paylaşır.
2. **Deterministik sembol adlandırma:**
   - Kanonik tür adı (`tam_sayi`, `metin`, `liste_tam_sayi`, `kayit_12`, `durum_7`) ve FNV-1a/SHA tabanlı deterministik kısa ek ile sembol adı üretilir (`__kadir_mono_<mod>_<ad>__<kanonik_türler>`). `HashMap` iterasyon sırasına bağlı rastgelelik yoktur.
3. **Sonsuz monomorphization ve büyüyen tür zinciri koruması:**
   - Mevcut `64` örnek sınırı (`K0348`) korunur ve iki ek koruma eklenir:
     1. **Tür derinliği sınırı (`MAX_TYPE_DEPTH = 16`):** `Kutu[Kutu[Kutu[...]]]` gibi iç içe türlerin derinliği 16'yı aşarsa somutlaştırma durdurulur (`K0348`).
     2. **Tek tür şablonu için özyinelemeli büyüme tespiti:** `instantiate_func` aktif yığınında (`InstState::Checking`) aynı `FuncGlobalKey` için bir önceki çağrıdan daha derin `Ty` argümanı geliyorsa (polimorfik özyineleme: `f(x)` içinden `f(Kutu::yeni(x))`), 64 limitini beklemeden erken derleme hatası (`K0348`) verilir.
4. **Derleme süresi, bellek ve RC+COW runtime etkisi:**
   - Önbellek isabetinde yeniden AST/sema taraması yapılmaz.
   - Somutlaştırılan her generic kayıt `KadirKayit` (`TUR_KAYIT`), her generic enum `KadirDurum` (`TUR_DURUM`) olarak mevcut `elem_kinds` / `elem_info` kurallarını kullanır; runtime C ABI ve Cranelift imzaları değişmez (`ptr`, `i64`, `f64`, `i8`).

---

## 6. Mevcut Özelliklerle Uyumluluk

| Mevcut Özellik | 12F Uyumluluk Sözleşmesi |
|---|---|
| `Seçenek[T]` & `Sonuç[T, H]` | `builtin_generic_enums()` aynı `GenericEnumTemplate` mekanizmasıyla kullanıcı tanımlı `durum[T]` ile birleşir; `Seçenek[Kutu[T]]` ve `Kutu[Sonuç[T, H]]` doğrudan çalışır. |
| `eşle` | Somutlaştırılmış `EnumSchema` üzerinden mevcut Maranget `exhaustiveness` ve ulaşılamayan kol denetimi değişmeden çalışır. |
| `sabit` / `değişken` | Generic iş parametreleri, yerel değişkenler ve generic kayıt alanları `Binding::is_const` / COW alias kurallarına tam uyar. |
| Kayıtlar ve Modüller | Modül dışa aktarma, yol güvenliği ve döngü denetimi şablon tanımlarına genişletilir. |
| Closure & Yüksek Dereceli İşler | Genel iş içine closure (`(T -> U)`) geçirilebilir; closure içinden somutlaşmış `T` yakalanabilir. `FuncSig` her somutlaştırmada tamamen somut `Ty` türlerini içerir (soyut `Ty::Param` asla `kadir-ir`'a sızmaz). |
| `süz`, `dönüştür`, `katla` | Genel iş gövdesindeki `T listesi` üzerinde `süz`/`dönüştür`/`katla` çağrıları `T` somutlaştıktan sonra mevcut lowering yolunu kullanır. |
| RC+COW & Linux x86-64 ELF | Tüm somut generic türler mevcut `TUR_KAYIT` / `TUR_DURUM` / `TUR_KAPAMA` RC+COW kurallarını izler; Wasm closure/generic kod üretimi kapsam dışıdır. |

---

## 7. Güvenlik ve Hata Kontrolü

| # | Risk | Çözüm | Kabul Testi |
|---|---|---|---|
| 1 | **Tür parametrelerinin yanlış eşleştirilmesi** | `TypeSubst` haritasında arity ve sıra birebir doğrulanır (`K0382`/`K0353`). | Yanlış sayıda tür argümanı reddedilir. |
| 2 | **Aynı isimli tür parametrelerinin kapsam çakışması** | Tür parametresi adları yalnızca kendi `tür[T]` / `durum[T]` / `iş[T]` bloğunda geçerlidir; dış kapsam gölgelenmez. | Aynı dosyada iki farklı `Kutu[T]` ve `Sarmal[T]` birbirini etkilemez. |
| 3 | **Özyinelemeli generic tanımlar (sonlu vs. büyüyen)** | Aynı şablon ve aynı tür argümanlarıyla özyinelemeli ADT (`durum BağlıListe[T]: ...`) ve sonlu karşılıklı özyinelemeli türler ön-kayıt (`mono_enums`/`mono_records`) ile **desteklenir**; sürekli büyüyen tür zinciri (`A[T] -> A[Kutu[T]]`) ise `K0355` ile reddedilir. | `BağlıListe[tam sayı]` ve `CiftAgac[T]`/`TekAgac[T]` çalışır; `Büyüyen[Kutu[T]]` `K0355` ile reddedilir. |
| 4 | **Sonsuz monomorphization** | `MAX_TYPE_DEPTH = 16`, büyüyen özyineleme erken tespiti ve 64 örnek sınırı (`K0348`). | Polimorfik özyinelemeli iş paniksiz `K0348` ile durur. |
| 5 | **Modül ve paket sınırlarında tür kimliği** | Şablon kimliği `(ModülKimliği, ŞablonAnahtarı)` çiftiyle tutulur; iki farklı modüldeki aynı adlı `Kutu[T]` karışmaz. | İki modülden gelen aynı adlı farklı generic türler çakışmaz. |
| 6 | **IR doğrulayıcıya soyut tür sızması** | `kadir-ir` içinde `Ty::Param` yoktur; `ir_ty` somut olmayan tür görürse sema aşamasında yakalanmış olur. | Tüm valid programlar `verify::verify` geçer; `FuncSig` yalnızca somut `Ty` taşır. |
| 7 | **Generic türlerin RC+COW sahipliği** | Somutlaşan alan/varyantların `elem_info` (`ELEM_HEAP=3` vs skaler) bilgisi somut `Ty`'den üretilir. | `Kutu[metin]` ve `Kutu[liste]` kopyalanıp değiştirildiğinde `KADIR_LEAK_CHECK=1` sıfır sızıntı verir. |
| 8 | **Derleyici kaynak tüketimi** | Önbellek tekilleştirmesi + derinlik/örnek limiti bellek patlamasını önler. | Çoklu çağrıda tek makine kodu örneği üretilir. |

---

## 8. Test Planı (12F Uygulaması İçin Kabul Matrisi)

1. **Tek tür parametreli kayıt (`Kutu[tam sayı]`, `Kutu[metin]`):** Farklı türlerle somutlaştırma ve alan okuma $\to$ doğru çıktı, `KADIR_LEAK_CHECK=1` sıfır sızıntı.
2. **Çok tür parametreli kayıt (`Çift[tam sayı, metin]`):** İki parametrenin doğru eşlenmesi $\to$ başarılı derleme ve çalışma.
3. **Genel enum (`durum SonucKutusu[T, H]`):** Varyant oluşturma ve `eşle` ile eksiksiz durum denetimi $\to$ başarılı.
4. **İç içe generic türler (`Kutu[Kutu[metin]]`, `DiziKutusu[Kutu[tam sayı]]`):** Doğru derinlik ve COW semantiği $\to$ sıfır sızıntı.
5. **Genel iş parametresi (`kutudan_seceneğe[T]`):** `Kutu[T]` alıp alan okuma $\to$ doğru sonuç.
6. **Genel iş dönüş değeri (`kutula[T]`):** Yeni `Kutu[T]` döndürme ve çağıran tarafta kullanma $\to$ doğru sonuç ve RC dengesi.
7. **Tür çıkarımı:** Açık tür argümanı yazılmadan `kutula işini "selam" ile yap` $\to$ `Kutu[metin]` çıkarılır.
8. **Açık tür argümanları:** `SonucKutusu[tam sayı, metin]::Boş` ve `boş_kutu[tam sayı]` $\to$ başarılı; uyumsuz türde açık hata.
9. **Özellik uygulaması (`özellik Özetlenebilir` + `uygula`):** Metot çağrısının doğru `TraitImpl`'e bağlanması $\to$ doğru çıktı.
10. **Özellik kısıtları (`T: Özetlenebilir`):** Uygulayan türde geçer; uygulamayan türde `K0403` derleme hatası verir.
11. **Birden fazla özellik kısıtı (`T: Özetlenebilir + Eşlenebilir`):** Her iki kısıt da sağlanınca geçer; biri eksikse hata verir.
12. **Hatalı ve çakışan uygulamalar:** Eksik metot (`K0401`), çakışan ikinci `uygula` (`K0402`), yetim kuralı ihlali, belirsiz metot (`K0404`) $\to$ paniksiz Türkçe hata.
13. **Modül üzerinden generic kullanım:** Başka modülden dışa aktarılan `tür[T]`, `durum[T]`, `iş[T]` ve `özellik` kullanımı $\to$ native ELF başarılı.
14. **Recursive generic çağrılar:** `T` sabit kalarak özyinelemeli çalışan genel iş (ör. iç içe liste/sayı sayacı) $\to$ doğru sonuç.
15. **Sonsuz monomorphization engeli:** Her adımda `Kutu[T]` büyüten özyinelemeli genel iş $\to$ `K0348` ile derleme zamanında reddedilir (derleyici asılmaz).
16. **`Seçenek[T]` ve `Sonuç[T, H]` entegrasyonu:** `Kutu[Seçenek[tam sayı]]` ve `Sonuç[Kutu[metin], metin]` + `eşle` $\to$ doğru sonuç, sıfır sızıntı.
17. **Closure entegrasyonu:** Genel iş içinde `süz`/`dönüştür`/`katla` ile closure kullanımı ve generic parametre alan closure aktarımı $\to$ doğru sonuç.
18. **Native ELF ve `KADIR_LEAK_CHECK=1`:** Tüm olumlu ve hata yakalama (`şunu dene`) senaryolarında çıkışta `0` canlı heap nesnesi.

---

## 9. Kapsam ve Önerilen Uygulama Sırası

Önerilen sıra (bağımlılık sırasına göre):
1. **12F-A — Kullanıcı Tanımlı Genel Türler (`tür[T]`, `durum[T]`):** ✅ Tamamlandı (`TypeTemplateId`, `GenericTypeRef`, `GenericRecordTemplate`, `GenericEnumTemplate`, `mono_records`/`mono_enums`, alan/varyant çıkarımı, sonlu recursive `BağlıListe[T]` ve karşılıklı özyineleme, `K0355` büyüyen zincir + `MAX_TYPE_DEPTH = 16` koruması).
2. **12F-B — Genel İşler ve Tür Çıkarımı (`iş[T]`):** ✅ Tamamlandı (`FuncDef.type_params`, `FuncParam.ty`, `FuncCall.type_args`, `FuncRef.type_args`, `resolve_func_type_args` ile özyinelemeli `TypeSubst` ve çelişki denetimi `K0390`, `instantiate_func` içinde `MAX_TYPE_DEPTH = 16` + büyüyen tür zinciri koruması `K0348`, birinci sınıf `AD[T] işi` ve `süz`/`dönüştür`/`katla` entegrasyonu).
3. **12F-C — Özellik (Trait) Sistemi ve Kısıtlar (`özellik`, `uygula`, `T: Kısıt`):** Genel işler ve genel türler hazır olduktan sonra kısıt denetimi ve statik metot çözümlemesi bağlanır.
4. **12F-D — Modül Entegrasyonu ve Monomorphization Kararlılığı:** Modüller arası şablon/özellik dışa aktarma, yetim kuralı ve büyüyen tür zinciri (`K0348`) korumaları tamamlanır.
5. **12F-E — Test, Güvenlik Denetimi ve Dokümantasyon:** §8 test matrisinin tamamı (`KADIR_LEAK_CHECK=1` dahil) ve EN/TR dokümantasyon güncellemeleri tamamlanır.

---

## 10. Dokümantasyon Planı (12F Uygulaması Tamamlandığında)

- **Ana tasarım belgesi:** `docs/STAGE12F-DESIGN.md` (uygulama sonrası gerçekleşen test matrisiyle güncellenir).
- **Güncellenecek repo belgeleri:** `docs/LANGUAGE-GUIDE.md`, `docs/GRAMMAR.md`, `docs/TYPE-SYSTEM.md`, `docs/MEMORY-MODEL.md`, `docs/STAGE12-DESIGN.md`, `docs/ROADMAP.md`.
- **Güncellenecek web sitesi sayfaları (`site/src/content/docs/`):**
  - EN: `docs/language-guide/variables-and-types.md`, `docs/language-guide/functions.md`, `docs/language-guide/records-and-modules.md`, `docs/reference/syntax-and-keywords.md`.
  - TR: `tr/docs/language-guide/variables-and-types.md`, `tr/docs/language-guide/functions.md`, `tr/docs/language-guide/records-and-modules.md`, `tr/docs/reference/syntax-and-keywords.md`.

---

## 11. Teslim Sınırları

Bu aşamada **yalnızca teknik tasarım** hazırlanmıştır:
- Rust kaynak kodlarında (`crates/`) hiçbir değişiklik yapılmamıştır.
- Yerel commit oluşturulmamış, GitHub'a push yapılmamış, etiket/release açılmamıştır.
- Takip edilmeyen 5 `docs/` dosyasına dokunulmamıştır.
