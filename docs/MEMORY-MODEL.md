# Bellek Modeli Tasarımı

## 1. Hedefler
Kullanıcı bellek yönetmez. Güvenlik: kullanım-sonrası-serbest, çift-serbest, sarkan işaretçi imkânsız. Öngörülebilir (kullanıcı için "çöp toplayıcı duraklaması" yok), basit bir Runtime.

## 2. Karşılaştırma
| Model | Artı | Eksi | KADİR |
|---|---|---|---|
| İzleyici GC (mark-sweep, gen.) | Döngüleri toplar | Büyük Runtime, kök haritası (stack map) gerekir → Cranelift/LLVM entegrasyon yükü, duraklama | ✗ (şimdi) |
| Referans sayımı (RC) | Basit, deterministik, ayrık | Döngüde sızıntı, her kopyada sayaç maliyeti | ✓ |
| Rust tarzı sahiplik/ödünç | Sıfır maliyet | Kullanıcıya ömür kavramı → felsefeye aykırı | ✗ |
| Bölge/arena | Çok hızlı | Genel amaçlı için yetersiz | yalnız iç kullanım |
| **Değer semantiği + RC + yaz-kopyala (COW)** | Kullanıcıya "kopya" gibi görünür, döngü **oluşamaz** | Mutasyonda RC>1 ise kopyalama | ✓✓ **önerim** |

## 3. Karar: değer semantiği + RC + COW
- `Metin`, `Liste`, `Sözlük`, `Kayıt` ve `Durum` (`KadirDurum`, `TUR_DURUM = 7`) heap'tedir; başlıkta **RC sayacı**, tür etiketi ve veri işaretçisi bulunur. Parametresiz enum seçenekleri ek veri dizisi ayırmaz (`tipler = null`, `alanlar = null`). `eşle` desen eşlemede incelenen ifade bir kez değerlendirilir; yalnızca eşleşen kolun bağlanan heap alanları `retain` edilir ve kol kapsamı sonunda veya hata/erken dönüş yollarında serbest bırakılır.
- `yedek, meyveler olsun.` → O(1): aynı tampon paylaşılır, RC++. Birine `ekle` dendiğinde **RC>1 ise** önce kopyalanır (o tampon artık o değişkene özel). Kullanıcı hiç takma ad (alias) görmez; "listeyi başka listeye aktarma" doğal olarak güvenli.
- **Döngüsel referans yok:** iç içe veri **ağaç/DAG**'dır (bir liste kendini içeremez, çünkü eklerken kopya alınır). Bu yüzden RC **eksiksizdir**; çöp toplayıcıya ihtiyaç yok. (Gelecekte `Kayıt` içinde değiştirilebilir bağlantılar eklenirse bu garanti yeniden değerlendirilir — D-15 not.)
- Metinler **değişmez**; birleştirme yeni tampon ya da (RC==1) yerinde büyütme.
- İş parçacıkları ⏳: tek iş parçacıklı derlemede sayaç **atomik olmayan**, çok iş parçacıklı hedefte **atomik** olur; bu Runtime'ın derleme zamanı özelliğidir (`cfg`), dil anlamını değiştirmez.

## 4. Derleyici sorumlulukları
- **IR'da açık `kopyala/bırak` (retain/release):** Sahiplik geçişi analizi: son kullanımdan sonra `bırak`, gerekmeyen retain/release çiftlerini silen **iyileştirme** (Aşama 3, optimizer).
- Hata yollarında da `bırak` (çalışma zamanı hatası tek yönlü çıkış değil, açık kontrol akışı). Bu yüzden hata modeli bellek modelinden ayrılamaz (RUNTIME §4).
- Yığın üstü: `Tam`, `Ondalık`, `Mantık` değerleri değerdir; RC yok.

## 5. Güvenlik sınırları (belgelenmiş)
- Kullanıcı kodu işaretçi görmez; `kadir` ürettiği kod yalnızca Runtime çağrıları ve yığın yuvalarıyla çalışır.
- Üretilen kod "güvensiz" Rust Runtime'a çağrı yapar; Runtime'taki `unsafe` bloklar küçük tutulur ve her biri `// SAFETY:` ile belgelenir. Bellek tükenmesi → "Belleğim yetmedi." hatası (yakalanabilir değil; program Türkçe mesajla çıkar).
- Tam sayı taşması, sıra sınırı, yığın taşması (özyineleme derinliği): **dizayn gereği hata** (yığın taşması için protokol: derinlik sayacı veya `guard page` mesajı; Aşama 3 kabul ölçütü).

## 6. Döngüsüzlük kanıtı (D-28)
**İddia:** KADİR programında erişilebilir yığın nesneleri hiçbir zaman döngü oluşturmaz (dolayısıyla RC sızıntısız çalışır).
**Varsayımlar (dil kuralları):** (V1) Değerler yığın nesneleri üzerinde *değer semantiğiyle* görünür: `a olsun`/`artık`/argüman/dönüş her zaman **kopya** gibi davranır (arka planda RC++). (V2) Dilde değiştirilebilir *referans/işaretçi türü yoktur*. (V3) Heap nesnesini değiştiren her işlem (`ekle`, `çıkar`, `a[i] … olsun`, sözlük yazma) önce **tekilleştirir**: nesnenin RC'si 1 değilse kopyalar; sonra yerinde değiştirir.
**Kanıt (varsayımlar altında):** Bir nesne N'i değiştirirken yeni bir kenar `N → V` ekleyelim (V eklenen değerin nesnesi). Döngü oluşması için V'den N'ye bir yol olmalıdır. V3 gereği değişiklik anında RC(N)=1; tek referans, değiştirilen değişkenin kendisidir. V'den N'ye bir yol olsaydı, V'nin grafındaki bir nesne N'e *sayılı bir referans* tutardı ve RC(N) ≥ 2 olurdu (çünkü değişken referansı + o referans). Çelişki. Dolayısıyla yeni kenar döngü kapatamaz. Kenarlar yalnızca yaratımda (çocuklar önceden var) ve bu tekilleştirilmiş mutasyonda eklenir → her an graf DAG'dır. ∎
**Uygulama koşulları (kanıtın dayanağı, test edilecek):** (I1) Derleyici, bir değişkeni ifade olarak okurken **her zaman retain** eder (asla "taşıma" ile sayaç artırmadan referans vermez; taşıma optimizasyonu yalnızca son kullanımda ve retain/release çiftini *birlikte* siler). (I2) Runtime mutasyon işlevleri tekilleştirmeden önce hiçbir yazma yapmaz. (I3) `Hata` değerleri ve iş parçacığı geçişi referans üretmez.
**Tarihsel test planı notu (Aşama 1–3 döneminden):** İlk tasarım aşamasında heap veri yapıları henüz yokken yazılan rastgele işlem dizileriyle property-based grafik/fuzz doğrulaması planı ayrıca uygulanmayı beklemektedir (henüz tamamlanmamıştır).

**Güncel doğrulama durumu:**
- **Hedeflenmiş closure ve COW regresyon testleri (Aşama 12E ✅):** `kapama.rs::tests::kapama_rc_ve_temizlik_sizinti_yok`, `integration.rs::asama12e_kapama_ve_yuksek_dereceli_isler_native_ve_sizinti_yok` (closure listesi yakalama + COW ayrışma DAG testi + `şunu dene` hata yolu dahil) ve `integration.rs::asama12e_polimorfik_is_referansi_ve_derinlik_siniri` `KADIR_LEAK_CHECK=1` altında geçmiştir.
- **Rastgele işlem dizileriyle property-based grafik/fuzz doğrulaması:** Henüz uygulanmamıştır; tamamlanmış sayılmaz.

**Yeniden değerlendirme maddeleri:**
- **Kullanıcı tanımlı `kayıt` / `durum` (Aşama 8, 12B):** Değer semantiği + tekilleştirici mutasyon ile DAG kanıtı korundu.
- **Closure / Kapama (`KadirKapama`, Aşama 12E ✅):** `TUR_KAPAMA = 8` (`40` bayt, `8` bayt hizalı). `kadir_kapama_yeni` her `ELEM_HEAP` yakalamasını yalnızca bir kez `retain` eder; `ClosureNew` geçici yazmaçları ardından serbest bırakılır (çift retain yok). Salt okunur yakalama (`K0395`), tanım anı sıralaması (özyinelemesiz closure) ve mutasyonda zorunlu COW sayesinde closure içeren nesne grafı her an kesin bir DAG olarak kalır (`KADIR_LEAK_CHECK=1` ile doğrulandı).
- **Eşzamanlılık / paylaşılan değiştirilebilir durum:** Gelecek aşamalarda yeniden kanıt gerektirir.
