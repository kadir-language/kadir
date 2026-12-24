# Tip Sistemi Tasarımı

## 1. Seçim: Tip çıkarımlı **statik** sistem
| Seçenek | Artı | Eksi | KADİR için |
|---|---|---|---|
| Dinamik (Python) | En esnek, tip yazmaya gerek yok | Her değer etiketli (kutulu), her işlem çalışma zamanı denetimli → yavaş native kod; tip hataları programı çalıştırırken çıkar; "derleme/çalışma hatası ayrımı" belirsizleşir | ✗ |
| Statik, açık tür yazımı | Hızlı, güvenli | Kullanıcı tür yazmak zorunda → felsefeye aykırı | ✗ |
| **Statik + çıkarım** | Native hız, erken hata, kullanıcı tür yazmaz | Çıkarım hata mesajları iyi olmalı; "esnek" kodu sınırlar | ✓ **önerim = senin tercihin** |
Python esnekliğinden **bilinçli vazgeçilenler:** bir değişkenin türü sonradan değişemez (`yaş 20 olsun. yaş "elli" olsun.` hata), listede karışık türler yok. Bu, "belirsizliği reddet" ilkesiyle de örtüşür. Esneklik gerekirse ileride `Değer` (birlik türü) ⏳.

## 2. Türler (0.1)
`Tam` (i64) · `Ondalık` (f64, IEEE-754) · `Metin` (değişmez UTF-8) · `Mantık` · `Liste[T]` · `Sözlük[K,V]` · `Kayıt` (kullanıcı tanımlı) · `Durum` (kullanıcı tanımlı Enum / ADT, 12B) · `Seçenek[T]` (12D) · `Sonuç[T, H]` (12D) · `Boş` (yalnızca `yok`/değer dönmeyen iş) · `Hata`.
**Boş referans yok:** `yok` yalnızca `Boş` türünün değeridir; "değer olabilir ya da olmayabilir" durumu için yerleşik `Seçenek[T]` (12D) ve hata taşıma için `Sonuç[T, H]` (12D) kullanılır; kullanıcı tanımlı genel türler 12F kapsamındadır. (Milyar dolarlık hata.)
Kullanıcıya türler Türkçe adlarıyla görünür: "tam sayı", "ondalıklı sayı", "metin", "doğru/yanlış değeri", "liste", "sözlük".

## 3. Çıkarım
- **Yerel, ileri yönlü + birleştirme (unification).** Bir ad ilk `olsun`'da türünü alır. Boş liste/sözlük için tür değişkeni (`Liste[?a]`) açık kalır ve **ilk ekleme** ile sabitlenir; fonksiyon sonuna kadar sabitlenmezse hata: "`meyveler` listesine hiç eleman koymadığın için içinde ne tutacağını anlayamadım."
- Boş liste bir koşulun iki kolunda farklı türlerle sabitlenirse hata.
- **Örtük dönüşüm tek yönlü:** `Tam → Ondalık` (aritmetikte). Başka yok. `Ondalık → Tam` açık: `sayıyı tam sayıya çevir.` ⏳ yuvarlama kuralı kayıtlı (`aşağı/yukarı/yakın`).
- Karşılaştırma: `Tam`/`Ondalık` karışık olabilir; `Metin` sadece `Metin` ile (Türkçe alfabe sırası); `Mantık` yalnız `eşit/farklı`.
- `Liste`/`Sözlük` eşitliği **yapısal** (`==` elemanları karşılaştırır).

## 4. Denetim aşamaları (sorumluluk ayrımı)
1. **Çözümleme (resolver):** ek motoru + kapsam → her `Ad` bir `DeğişkenKimliği`ne bağlanır. Tanımsız/belirsiz adlar burada.
2. **Tip denetimi:** her ifadeye tür; uyuşmazlık burada.
3. **Akış denetimi:** kesin atanma (bir `olsun` dalında tanımlanıp dışarıda kullanılamaz), `geri ver` yolları, `döngüden çık` yalnız döngüde, `eşle` bloklarında eksiksiz durum (`exhaustiveness`) ve ulaşılamayan kol (`reachability`) denetimi, ulaşılamayan kod uyarısı.
Çıktı: **Tipli AST (TAST)** — IR üretimi yalnızca TAST'ı tanır.

## 5. Hata davranışı
Tür hataları iki kaynaklı gösterilir: "Burada `yaş` bir tam sayı olmalıydı (3. satırda `20 olsun` demiştin), ama sen 7. satırda metin veriyorsun."

## 6. İşlevler: çağrıya göre türleme
Parametre türleri yazılmaz. Her **farklı argüman türü demeti** için iş gövdesi bir kez, o türlerle denetlenir ve ayrı kod üretilir (monomorphization, C++ şablonları gibi). Kayıt: `topla[Tam,Tam]`, `topla[Ondalık,Ondalık]`.
- Avantaj: tür yazmadan, tür sınıfı sistemi olmadan, `+` gibi aşırı yüklü işlemler çalışır; hızlıdır.
- Maliyet: kod şişmesi (kabul), hata mesajı "çağrıdan geldi" izi taşımalı (`7. satırdaki çağrıdan, 3. satırdaki gövdede`).
- Özyineleme: tür demeti için "denetleniyor" işareti; dönüş türü, kendini çağırmayan ilk `geri ver`den çıkar; yoksa hata.
- Alternatif (reddedildi): Hindley–Milner + tür sınıfları. Daha zarif ama `+` gibi operatörleri Türkçe belgeleyip hata mesajlarına çevirmek ağır, ve Aşama 3'te ihtiyaç yok.

## 7. Tasarımda erken bırakılan kapılar
- Kullanıcı `Kayıt` türleri **nominal** olacak (ad ile eşleşme); AST/TAST'ta `TürKimliği` tipi baştan ayrı tutulur.
- `Hata` türü ileride `Hata[Neden]` olabilir; 0.1'de tek türdür.
- Eşzamanlılık: `Liste` COW + RC olduğundan iş parçacığı geçişinde `Send` benzeri bir işaret gerekecek → RC sayacı **atomik/atomik değil** seçeneği Runtime'ta saklı (MEMORY-MODEL).

## 8. Kapsam ve gölgeleme kuralları (ONAYLI, D-02 ile uyumlu)
1. **Kapsam birimleri:** üst düzey program, her **blok** (`öyleyse:`, `değilse:`, `şunu yap:`, `tut:`, `dene:` gövdesi) ve her **iş gövdesi**. Blok sözcüksel (lexical) iç içedir.
2. **Tanım (`olsun`)**: ad, bulunduğu kapsamda ve *görünür tüm dış kapsamlarda* tanımsız olmalıdır. Aksi hata. → **gölgeleme yoktur**.
3. **Güncelleme (`artık … olsun`)**: ad görünür bir kapsamda tanımlı olmalı; en yakın tanım güncellenir; tür değişmez.
4. **Döngü/dene değişkenleri** (`meyve`, `sorun`) yeni tanımdır, gölgeleme kuralına tabidir ve salt okunurdur.
5. **Blok sonunda** iç kapsamda tanımlanan adlar yok olur; dış kapsamda kullanımı "kapsam dışı" hatasıdır ("`x` yalnızca üstteki bloğun içinde vardı. Dışarıda kullanmak için bloğa girmeden önce tanımla.").
6. **İş gövdesi izole kapsamdır:** üst düzeyde tanımlı değişkenler **iş içinde görünmez** (ne okunur ne güncellenir); yalnızca parametreler ve iş içindeki tanımlar görünür. Bu, D-02'nin gölgeleme yasağıyla **çelişmez**: iş gövdesi dış kapsamı hiç görmediği için parametre/yerel adı üst düzeydeki adla aynı olabilir (örn. üst düzeyde `toplam`, işte yine `toplam`). (Önceki taslakta "dışarısı okunabilir" yazıyordu; kaldırıldı: bu hem global durum sürprizi hem D-02 ile çelişki üretiyordu.)
7. **Kesin atanma:** bir dalda tanımlanan değişken yalnızca o dalda vardır (madde 5). Dış kapsamdaki değişken tüm dallarda tanımlıdır.
8. İşler üst düzeyde tanımlanır; iş adları ayrı bir ad uzayındadır (iş `topla` ile değişken `topla` çakışmaz) ama bir iş adı değişken ile aynı olursa uyarı.

## 9. Aşama 12E — İş Türü (`Ty::Is`) ve Closure Yakalama Kuralları
- **Birinci sınıf iş türü:** Sema'da `Ty::Is { params, ret }` (IR'da RC yönetimli `Ty::Func`; gizli ilk parametre `Ty::EnvPtr` kullanıcı türü olarak görünmez).
- **İzole isimli iş vs. lexical closure:** İsimli `diye bir iş oluştur:` gövdeleri dış kapsamı görmemeye devam eder. Anonim closure'lar yalnızca tanımlandıkları sözcüksel kapsamdaki görünür dış değişkenleri **değerle** yakalar.
- **Salt okunurluk ve tanım kuralları:** Yakalanan dış değişken closure içinden değiştirilemez (`K0395`). Closure'lar kendi adını yakalayamaz (özyinelemeli closure ilk sürümde yok), karşılaştırılamaz (`K0393`) ve doğrudan yazdırılamaz (`K0394`).
- **İsimli iş değeri (`AD işi`):** Tekil somut imzaya bağlandığında (ör. `süz`/`dönüştür`/`katla` veya yüksek dereceli çağrı argümanı) sıfır-yakalamalı `KadirKapama` sarıcısına dönüştürülür; bağlamsız belirsiz referans `K0392` ile reddedilir.

## 10. Aşama 12F-A & 12F-B — Parametrik Türler ve Genel İş Çıkarımı
- **Şablon kimliği ve önbellek:** `TypeTemplateId = (CanonicalModule, decl_id)` ile yerel kimliklerden bağımsız şablon kimliği tutulur. `BağlıListe[T]` gibi sabit argümanlı sonlu özyineleme ön-kayıt ile desteklenir; sürekli büyüyen tür zinciri `K0355` / `K0348` ve `MAX_TYPE_DEPTH = 16` ile reddedilir.
- **Genel işler (`iş[T]`):** `TypeSubst` (`GenericTypeRef` + `unify_generic_type`) parametrelerden tür çıkarır; çelişki `K0390`, çıkarılamayan dönüş parametresi `K0389`, yanlış argüman sayısı `K0388` verir. Somutlaşmış genel işler `(FuncGlobalKey, Vec<Ty>)` önbelleğini paylaşır ve `AD[T] işi` ile sıfır-yakalamalı `KadirKapama` olarak aktarılabilir.
