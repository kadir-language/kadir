# KADİR Dil Kılavuzu 0.1

Her özellik için durum etiketi ayrıca belirtilir:
- **Tasarlandı / Onaylandı:** Tasarım tamamlandı, henüz kodlanmadı.
- **Uygulandı / Test edildi / Native doğrulandı:** Derleyicide çalışıyor, testleri geçti ve ELF çıktısı doğrulandı.

Her özellik 7 başlıkla anlatılır: **Örnek · Kesin anlam · Alternatifler · Reddedilenler · Belirsizlikler · Hata · Arka plan**.

## 0. Genel kurallar
- Cümle **nokta (`.`)** ile biter. Blok açan cümle **iki nokta (`:`)** ile biter. Soru koşulu **`?`** ile biter.
- Blok **`tamamdır.`** ile kapanır. Girinti anlamsızdır (önerilir, biçimlendirici düzeltir). Her blok kendi `tamamdır.`ını ister; `yoksa`/`değilse` kolları aynı bloğun parçasıdır, tek `tamamdır.` kapatır.
- Yorum: `#` satır sonuna kadar. ✏️ (`//` tam bölmeyle çakışmasın.)
- Tanımlayıcı: harf/`_`/rakam, rakamla başlamaz, **rakamla bitebilir** (`oyuncu1`, `ürün2026`, `sayı10`), boşluk içermez (`birinci_sayı`). Ayrılmış sözcük olamaz (GRAMMAR §Ayrılmış).
- Büyük/küçük harf: Türkçe kurala göre; `isim` = `İSİM` = `iSİm`; `ISIM` = `ısım`; `isim` ≠ `ISIM`. Ayrıntı: TURKISH-MORPHOLOGY §5.
- Sayı: `42`, `3.5` (kaynak kodda ondalık ayracı **nokta**, iki yanında rakam şart ✏️; `3,5` kaynak kodda hatadır. Ekrana `de` ile yazdırırken Türkçe `3,5` gösterilir; `sor` ile kullanıcı girdisinde ise hem `3,5` hem `3.5` kabul edilir). Metin: `"..."`, kaçışlar `\n \t \" \\ \{`. Mantıksal: `doğru`, `yanlış`. KADİR'de değişkenlere atanabilen genel bir `null`/`nil` boş değeri yoktur; `yok` yalnızca değer döndürmeyen işlerin derleme zamanı dönüş durumu (§11) ve JSON `null` gösterimi (§17) için kullanılır.
- Ek alan değişkenler **kesme işaretsiz** yazılır (`listeye`), sayılar ve özel adlar **kesmeyle** (`18'den`, `Ankara'dan`).

---
## 1. Değişken tanımlama ve güncelleme ✅ (ONAYLI: D-02 revize + Aşama 12A)
**Örnek**
```text
sabit pi 3.14159 olsun.
değişken yaş 20 olsun.
artık yaş 21 olsun.
yaş artık 22 olsun.
bakiye artık bakiye + 500 olsun.
```
**Kesin anlam (iki ayrı fiil, iki ayrı iş):**
- `[değişken] AD [,] İFADE olsun.` — **değiştirilebilir yeni değişken** yaratır (eski `AD İFADE olsun.` biçimi geriye dönük uyumludur). `AD` görünür kapsamda zaten varsa **HATA** (`K0303`).
- `sabit AD [,] İFADE olsun.` — **yeniden atanamayan ve mutasyona kapalı bağ** yaratır (çalışma zamanında hesaplanan değerler de `sabit` olabilir). Sabit bir ada `artık`, `artır`/`azalt`, liste/sözlük/kayıt mutasyonu uygulanması **HATA**dır (`K0365`).
- `AD [,] artık İFADE olsun.` veya `artık AD [,] İFADE olsun.` — **yalnızca güncelleme**. `AD` tanımlı değilse **HATA**.
- Yazım hatası artık **asla** sessizce yeni değişken yaratmaz; uyarı değil hata.
- Güncellenen değerin türü, değişkenin türüyle aynı olmalı (tam→ondalık örtük genişleme yok; sabitlenen tür değişmez).
- **Gölgeleme yok:** iç blokta, dış bir bloktaki adla `olsun` hata. Blok sonunda iç bloğun yeni değişkenleri yok olur; aynı ad sonradan yeniden tanımlanabilir.
- **COW koruması:** `sabit` bağdan başka bir değişkene atama yapıldığında RC+COW değer semantiği sayesinde kopya üzerindeki mutasyonlar sabit bağı etkilemez.
**Reddedilenler:** `yaş = 20.` · `yaş 20 olur.` · `yaş olsun 20.` · eski biçim `yaş 21 olsun.` (güncelleme için).
**Arka plan:** Sembol tablosuna bağlama, yerel yuva ayırma, ilk atamada tip sabitleme.

## 2. Artırma / azaltma ✅
**Örnek:** `yaşı 1 artır.` · `sayıyı 2 azalt.` · `yaşı artır.` ✏️(Miktar yoksa hata: ister kullanıcı)
**Anlam:** `AD(belirtme) MİKTAR artır/azalt.` ⇔ `AD, AD + MİKTAR olsun.` (aynı tür kuralları).
**Reddedilenler:** `yaş++` · `yaşa 1 ekle` (liste `ekle`siyle çakışır) · `yaşı artır 1.`
**Belirsizlik:** `yaşı` = `yaş`+belirtme, ya da `yaşı` adlı değişken. İkisi birden tanımlıysa hata (TURKISH-MORPHOLOGY §4).
**Hata (miktarsız):** "3. satırda takıldım. Yaşı artırmamı söyledin ama ne kadar artıracağımı belirtmedin. Örneğin 'yaşı 1 artır' yazabilirsin."
**Arka plan:** Kontrollü (taşma denetimli) toplama, yazma.

## 3. Yazdırma ✅
**Örnek:** `isim de.` · `"Merhaba" de.` · `"Merhaba {isim}!" de.` ✏️
**Anlam:** İFADE değerini ekrana yazar, sonuna satır sonu ekler. Biçimler: tam sayı `42`; ondalık: **ekrana (`de`) Türkçe virgül `3,5`**; dosyaya yazma ve makine çıktısı daima nokta `3.5` (D-18 ONAYLI); mantıksal `doğru/yanlış`; liste `[1, 2, 3]`; sözlük `{"a": 1}`; `yok` → `yok`.
**Metin içi değer:** `{ad}` yalnızca *yalın ad* içerir (ek yok, ifade yok). Kaçışlar: `\{` düz `{` yazar. Boş `{}` veya iç içe süslü parantez (`{a{b}}`) veya kapanmamış `{` **derleme zamanı hatasıdır**. Ondalık sayılar ekrana Türkçe virgülle (`1,5`) yerleşir. Tanımsız `{ad}` Türkçe hata verir.
**Reddedilenler:** `de isim.` · `isim yazdır.` · `"a" + 5 de.` (metin+sayı toplanamaz; `"a {5}" de.` kullan).
**Hata:** "`isim` diye bir değişken bulamadım. Önce `isim` için bir değer belirlemelisin." (`isim "Kadir" olsun.`)
**Arka plan:** `kadir_yaz_*` Runtime çağrısı; stdout tamponlu, çıkışta boşaltılır.

## 4. Matematik ✅
**Örnek:** `toplam, a + b olsun.` · `bölüm, a / b olsun.` · `kalan, a % b olsun.`
**Operatörler:** `+ - * / // %` ve parantez, tekli `-`.
**Öncelik (yüksekten alçağa):** parantez › tekli `-` › `* / // %` › `+ -`; eşit öncelikte soldan sağa.
**Tür kuralları:**
- `Tam op Tam` → `Tam` (`+ - * // %`), **`/` her zaman `Ondalık`** (`30 / 20 = 1,5`). ✅ D-21 ONAYLI
- `Tam op Ondalık` → `Ondalık` (Tam örtük genişler).
- `//` tabana bölme (−∞'a yuvarlar), `%` bölenin işaretini taşır ve daima `a == (a // b) * b + a % b` sağlanır. Örnekler: `7 // 2 = 3`, `-7 // 2 = -4`, `7 // -2 = -4`, `-7 // -2 = 3`; `7 % 2 = 1`, `-7 % 2 = 1`, `7 % -2 = -1`, `-7 % -2 = -1`. Ondalıkta `//`: `floor(a/b)` (Ondalık döner).
- Tam sayı 64 bit işaretli; **taşma = çalışma zamanı hatası** (sessiz sarma yok).
- **Sıfıra bölme (`/`, `//`, `%`; ondalık dâhil) = çalışma zamanı hatası** "Sıfıra bölemem."
- `Metin + Metin` birleştirir; başka `+` karışımı tür hatası.
**Reddedilenler:** `a bölü b` · `a ** b` (üs: ⏳ `a üzeri b`).
**Hata:** "5. satırda takıldım. Bir metin ile bir sayıyı toplamaya çalışıyorsun. Metne sayı eklemek için `\"yaş: {yaş}\"` biçimini kullanabilirsin."

## 5. Karşılaştırma, mantık ve koşul ✅✏️
**Örnek**
```text
yaş 18'den büyük mü? öyleyse:
    "Girebilirsin" de.
yoksa yaş 13'ten büyük mü? öyleyse:
    "Ailenle gel" de.
değilse:
    "Biraz daha büyü" de.
tamamdır.
```
**Yüklemler** (özne + [ek almış karşılaştırılan] + yüklem):
| Kalıp | Anlam |
|---|---|
| `X Y'den büyük mü?` | X > Y |
| `X Y'den küçük mü?` | X < Y |
| `X Y'e eşit mi?` | X == Y |
| `X Y'den farklı mı?` | X != Y |
| `X en az Y mi?` | X ≥ Y |
| `X en çok Y mu?` | X ≤ Y |
| `A doğru mu?` / `A yanlış mı?` | mantıksal sınama |
| `L'de/L içinde X var mı?` → bkz. Liste | üyelik |
**Birleştirme:** her yan tümce kendi öznesini taşır; tüm tümce **tek** soru ekiyle biter:
`yaş 18'den büyük ve yaş 65'ten küçük mü?` · `a 0'a eşit veya b 0'a eşit mi?`
`değil` yüklemden sonra gelir ve **o yan tümceyi** tersler: `yaş 18'e eşit değil mi?`. `ve` `veya`'dan güçlüdür; parantez geçersiz kılar.
**Soru eki uyumu (ZORUNLU, D-24 ONAYLI):** `mi/mı/mu/mü` önceki sözcüğün son ünlüsüne uymak zorundadır (`büyük mü`, `eşit mi`). Yanlışsa hata: "Burada `büyük mü?` yazmalısın. Soru eki, kendisinden önceki kelimenin son ünlüsüne uymalı." Önceki öğe sayıysa okunuşun son ünlüsü esas alınır (`en az 5 mi`: beş→e→mi).
**Zincir:** `öyleyse:` kolu; ardından 0+ `yoksa KOŞUL öyleyse:`; ardından 0/1 `değilse:`; tek `tamamdır.`. Koşul olmayan `değilse` önce gelemez.
**Bu koşul bir değer de olabilir:** `reşit, yaş 18'den büyük olsun.` (soru eki yok, "olsun" ile) ✏️ → `Mantık`.
**Reddedilenler:** `eğer yaş > 18` · `yaş > 18 mi?` (sembol+soru karışımı) · `yaş 18'den büyük mü ve küçük mü?` (özne eksiltmesi 0.1'de yok; hata mesajı tam yazımı gösterir) · iç içe `?` parantezsiz.
**Belirsizlik:** `ve` hem koşul bağlacı hem argüman listesi ayıracı (§11). Koşulun içindeki `ve` her zaman mantıksaldır; argümanda mantıksal ifade parantez ister.
**Hata:** "7. satırda takıldım. `yoksa` dedin ama bir koşul vermedin. `yoksa yaş 13'ten büyük mü? öyleyse:` gibi yazmalısın. Koşulsuz kol için `değilse:` kullan." / "Bu işlemin nerede biteceğini anlayamadım. Açtığın bölümü `tamamdır.` ile kapatmalısın."
**Arka plan:** AST `Eğer{kollar, değilse}`; IR'da koşullu dallanma; `ve/veya` kısa devre.

## 6. Tekrar ✅
**6a. Belirli sayıda:** `5 kere şunu yap:` … `tamamdır.` — İfade `Tam` olmalı; `0` ise hiç çalışmaz; **negatifse (`< 0`) çalışma zamanı hatası** ("Tekrar sayısı negatif olamaz."). Sayaç değişkeni verilmez (⏳ `5 kere, sıra olarak şunu yap:`).
**6b. Koşullu:** `sayı 10'dan küçük olduğu sürece şunu yap:` — Koşul, §5 yüklemlerinin **-DIK sıfat-fiil** biçimidir (`büyük olduğu`, `eşit olduğu`, `en az 5 olduğu`, `eşit olmadığı`); soru eki yok. Birleştirme `ve/veya` ile.
**6c. Liste üzerinde:** `meyvelerin her birini meyve olarak aklında tut:` — `meyve` **yalnızca bu bloğun içinde** yaşayan, her turda listeden gelen bir *kopya*dır; bloğun içinde `meyve`'ye atama yapılırsa listeyi etkilemez, hata verir (salt okunur). Dolaşım sırası = ekleme sırası. Sözlük: `puanların her birini anahtar ve değer olarak aklında tut:`.
**Kesme:** `döngüden çık.` · `sonrakine geç.` ✏️ (eksikti)
**Reddedilenler:** `5 defa` · `her meyve için` · döngü içinde döngüden çıkış etiketi (⏳).
**Hata:** "Döngü değişkeni `meyve`, döngü bittiğinde yok olur; dışarıda kullanmak için önce başka bir değişkene aktar." / "`sayı 10'dan küçük olduğu sürece` döngüsünde `sayı`'yı hiç değiştirmiyorsun; sonsuz döngü olabilir" (uyarı).
**Arka plan:** IR'da `başlık/gövde/çıkış` blokları; liste dolaşımı indeks tabanlı, dolaşırken listeyi değiştirmek **hata** (çalışma zamanı: "Dolaşırken listeyi değiştiremezsin").

## 7. Girdi ✅
**Örnek**
```text
"Adın ne?" diye sor, cevabı isim olarak aklında tut.
"Kaç yaşındasın?" diye sor, cevabı yaş olarak tam sayı biçiminde aklında tut.
```
**Anlam:** İstemi yazar, bir satır okur (sondaki satır sonu atılır). Biçim sözü yoksa `Metin`. `tam sayı biçiminde` / `ondalıklı sayı biçiminde` (hem `3,5` hem `3.5` kabul edilir) / `doğru-yanlış biçiminde`: ayrıştırır; başarısızsa çalışma zamanı hatası ("`yaş` için tam sayı bekliyordum ama \"abc\" yazdın."). Girdi sonu (EOF) veya geçersiz UTF-8 → hata.
**Genel kalıp:** `, SONUCU AD olarak aklında tut.` herhangi bir *değer üreten* cümlenin ardına eklenebilir (`oku`, `sor`, işler…).
**Reddedilenler:** `isim = sor("Adın ne?")` · `cevabı yaş yap.`
**Hata:** "`yaş` için tam sayı bekliyordum ama `yirmi` yazdın. Rakamlarla yazmalısın."
**Arka plan:** `kadir_sor` → UTF-8 doğrulamalı satır; geçersiz UTF-8 → hata.

## 8. Liste ✅ (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 3A)
```text
meyveler boş liste olsun.                    # boş; eleman türü ilk ekleme/ibareden çıkar
sayılar [1, 2, 3] olsun.                     # köşeli liste literali (Uygulandı · Test edildi · Native doğrulandı)
meyvelere "elma" ekle.                       # sona ekler
meyvelerden "elma" çıkar.                    # ilk eşleşeni siler; yoksa hata
meyvelerin 2'nci elemanını çıkar.            # sıra tabanlı (1'den başlar)
meyvelerin 2'nci elemanı "kiraz" olsun.      # değiştir  (≡ meyveler[2] "kiraz" olsun.)
meyvelerde "elma" var mı?                    # üyelik (koşul)
meyvelerde "elma" ara, sırasını sıra olarak aklında tut.   # bulunamazsa 0
meyvelerin eleman sayısı de.                 # uzunluk (ifade)
meyveleri sırala.   /  meyveleri büyükten küçüğe sırala.   # yerinde
meyvelerin hepsini sebzelere ekle.           # aktarma (sonuna)
yedek, meyveler olsun.                       # kopya (COW, bkz. MEMORY-MODEL)
meyveleri boşalt.
```
**Kesin anlam:** Sıra **1 tabanlı** (insan dili). Geçersiz sıra → "Listede 5. eleman yok; listenin 3 elemanı var." Elemanlar **aynı türde** olmalıdır (`Liste[Tam]`). Sıralama: sayılarda sayısal, metinde **Türkçe alfabe sırası** (a b c ç d e f g ğ h ı i j k l m n o ö p r s ş t u ü v y z; deterministik tablo, ICU yok), mantıksalda `yanlış<doğru`; diğer türde hata.
**Alternatif:** bracket erişimi `meyveler[2]`. (Tek ek.)
**Reddedilenler:** `meyveler.append("elma")` · `meyvelere ekle "elma"` (fiil sonda) · `meyveleri sil` · `meyvelerin sonuncusu` (⏳ `son elemanı`).
**Belirsizlik:** `meyvelere` yalnızca yönelme ekidir; `meyve`+`ler`+`e` okuması **yoktur** (çoğul ek değişken başvurusunda çözülmez, TURKISH-MORPHOLOGY §3.2).
**Hata:** "`meyvelere` dedin ama `meyveler` bir liste değil, bir tam sayı. Liste olmayan bir şeye `ekle` diyemem."

## 9. Sözlük ✅
```text
puanlar boş sözlük olsun.
puanlar["Ahmet"] 90 olsun.
puanlar["Ahmet"] de.
puanlarda "Ahmet" var mı?
puanlardan "Ahmet" çıkar.
puanların eleman sayısı de.
```
Anahtar türü: `Tam`, `Metin`, `Mantık` (hashlenebilir). Değer türü sabit. **Sıra = ekleme sırası** (deterministik). Eksik anahtar okuma: "`puanlar` içinde `"Ali"` diye bir anahtar bulamadım." (yakalanabilir çalışma zamanı hatası). Yazma, yoksa ekler, varsa değiştirir (listeden farklı).

## 10. Metin işleme ✅ (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 4C; bkz. §14)
`metnin uzunluğu` · `metni büyük harfe çevir` (Türkçe I/İ kurallı) · `metinde "a" var mı?` · bölme/birleştirme (§14'teki tam listeyle birlikte uygulandı ve native doğrulandı). Metin **UTF-8**, uzunluk ve indeks **grafem kümesi** (Unicode UAX #29, `unicode-segmentation`) esaslıdır (D-19 ONAYLI): `é` (e+◌́) = 1, bayrak/aile emojisi = 1, `"Kadir"` = 5. Liste indeksi ise eleman sırasıdır. Bellekte metin UTF-8'dir.

## 11. İşler (fonksiyonlar) ✅ (ONAYLI: D-10 "sadeleştirilmiş A")
```text
topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.

topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
toplam de.
```
**Kesin anlam**
- Başlık: `AD diye bir iş oluştur:`. `AD` tek sözcüktür (fiil kökü veya ad; ayrılmış olamaz).
- **Parametre bildirimi gövdenin İLK cümlesidir ve zorunludur** (parametre yoksa yazılmaz): `P1 [ve P2 [ve P3 …]] sayıları|sayıyı al.` Parametre adları açıkça ve sırayla bellidir; sayı = parametre sayısı. Bildirimdeki isim/ek (`sayıları`, `sayıyı`, `değerleri`, `değeri`, `metinleri`…) yalnızca *okunuş* içindir: tek parametre → belirtme biçimi (`sayıyı al`), çok parametre → `sayıları al`; ipucu sözcüğü **tür kısıtı değildir** (0.1'de tür denetimine katılmaz; ⏳ isteğe bağlı kısıt). Uyumsuzluk (iki parametre + `sayıyı`) hata.
- Çağrı **cümle**dir: `AD işini A1 [ve A2 …] ile yap[, sonucu X olarak aklında tut].` Argüman sayısı parametre sayısına eşit olmalı, aksi hata. Argümanlar sırayla bağlanır; argüman ifadeleri aritmetik/atom (mantıksal ifade parantezli).
- Sonuç değeri alınmayacaksa `, sonucu …` kısmı atlanabilir; ama iş değer döndürüyorsa ve sonuç atılırsa uyarı.
- Dönüş: `İFADE sonucunu geri ver.`; değer dönmeyen iş: `işten çık.` veya gövde sonuna ulaşma (değer döndürmeyen işin sonucu değişkene atanamaz; genel bir `null`/`yok` veri değeri yoktur). Bir işin bir yolunda değer, bir yolunda değer yok dönmesi derleme zamanı hatasıdır.
- **İç içe/ifade içi çağrı 0.1'de YOK** (ertelendi, Aşama 3 sonrası): `toplam, (topla işi …) olsun` geçersiz; hata "Önce işi ayrı bir cümlede yap, sonucunu bir değişkende tut."
- Özyineleme serbest. Dönüş türü, kendini çağırmayan en az bir `geri ver` yolundan çıkar.
- Aynı ad iki kez tanımlanamaz (aşırı yükleme yok); iş tanımı yalnız üst düzeyde.
- Kapsam kuralları → TYPE-SYSTEM §8.
**Belirsizlik:** `ve` argüman listesinde sıralama bağlacıdır (koşuldaki mantıksal `ve` ile karışmaz; çünkü çağrı kalıbı `… ile yap` ile biter ve argümanda koşul yok).
**Hata örnekleri:** "`topla` işine 3 değer verdin ama bu iş 2 değer alıyor (birinci, ikinci)." · "`topla` diye bir iş bulamadım."
**Arka plan:** Çağrı türlerine göre ayrı üretim (TYPE-SYSTEM §6), Cranelift'te ayrı fonksiyon, hata yayılımı için `err_check`.
**Uygulama durumu:** Aşama 3'te tamamlandı (monomorphization, özyineleme, izole kapsam, değer döndürme ve `işten çık.`).

## 12. Hata yakalama (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 4A)
```text
şunu dene:
    sonuç, 10 // 0 olsun.
bir hata çıkarsa, hatayı sorun olarak aklında tut:
    sorun de.
tamamdır.
```
**Anlam:** Gövdede oluşan **çalışma zamanı hatalarını** (Sıfıra bölme, dosya yok, sayı ayrıştırma, sıra/anahtar yok, taşma, özyineleme derinliği, geçersiz tarih…) yakalar; `sorun` türü `Metin` (hata açıklaması). Gövde bitince `sorun` ve gövdedeki yeni değişkenler yok olur ve tüm RC nesneleri serbest bırakılır.
**Derleme zamanı hataları (söz dizimi, tip, tanımsız değişken) bu yapı ile yakalanamaz** ve gizlenemez.
**Hata yoksa** `bir hata çıkarsa` kolu atlanır. Yakalanmayan hata → program mesajı yazar, çıkış kodu 1.

## 13. Dosya ve klasör işlemleri (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 4B)
```text
"notlar.txt" dosyasını oku, içeriğini notlar olarak aklında tut.
notları "sonuç.txt" dosyasına yaz.
notları "sonuç.txt" dosyasının sonuna ekle.
"notlar.txt" dosyasını "yedek.txt" konumuna kopyala.
"yedek.txt" dosyasının adını "yeni.txt" yap.
"yeni.txt" dosyasını sil.
"Belgeler" klasörünü oluştur.
"Belgeler" klasörünün içindekileri listele, sonucu dosyalar olarak aklında tut.
"Belgeler" klasörünü sil.
```
**Anlam:** Oku = tüm dosya UTF-8 `Metin`; geçersiz UTF-8 → yakalanabilir hata. Yaz = yoksa oluştur, varsa **atomik** olarak üzerine yazar (aynı klasörde geçici dosyaya yazılıp yeniden adlandırılır → yarım yazım yok). Ekle = sona ekler, yoksa oluşturur.

## 14. Metin işleme (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 4C)
- Türkçe I/İ dönüşümü: `isim metnini büyük harfe çevir.` / `isim metnini küçük harfe çevir.` (`i` → `İ`, `I` → `ı`).
- Grafem uzunluğu ve indeksleme: `isim'in karakter sayısı`, `isim[1]`, `isim'in 1'inci ile 5'inci karakterleri`.
- Birleştirme, arama, değiştirme, bölme, kırpma: `a + b`, `metin içinde "kadir" var mı?`, `metin "merhaba" ile başlıyor/bitiyor mu?`, `metin içindeki "eski" yerine "yeni" koy.`, `csv metnini "," ile böl, sonucu parcalar olarak aklında tut.`, `yazi metninin boşluklarını temizle.`.

## 15. Tarih, saat ve monotonik süre (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 4D)
- Sistem tarihi/saati/dilimi: `şu anki tarihi tarih olarak aklında tut.`, `şu anki saati saat olarak aklında tut.`, `şu anki zaman dilimini dilim olarak aklında tut.`
- Monotonik süre (ms): `baslangic, şimdiki süre olsun.`
- Tarih/saat hesabı: `t1'e 15 gün ekle, sonucu t2 olarak aklında tut.`, `s1'e 4 saat ekle, sonucu s2 olarak aklında tut.`, `t1 ile t2 arasındaki gün farkını fark olarak aklında tut.`

## 16. Etkileşimli mod (REPL) ve proje araçları (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 4E/4F)
- `kadir` (argümansız) etkileşimli oturum başlatır; önceki değişkenler, türler ve işler oturum boyunca korunur.
- `kadir yeni <ad>`, `kadir test [yol]`, `kadir biçimle <yol>` ve `kadir çalıştır` (`kadir.toml` manifest desteği).

## 17. Web, ağ, veritabanı ve WebAssembly (Durum: Uygulandı · Test edildi · Native/Wasm doğrulandı — Aşama 5)
- **JSON (5B):** `ham metnini JSON olarak çöz, sonucu veri olarak aklında tut.` · `veri["alan"]` · `veri'yi metne çevir, sonucu s olarak aklında tut.` · `boş JSON nesnesi` / `boş JSON dizisi` · `ham geçerli JSON mu?`
- **HTTP İstemcisi (5C):** `"URL" adresine GET isteği gönder, yanıtı cevap olarak aklında tut.` · `cevabın durum kodunu d olarak aklında tut.` · `cevabın içeriğini icerik olarak aklında tut.`
- **HTTP Sunucusu (5D):** `web sunucusu oluştur.` · `"/" adresine GET isteği geldiğinde: "Merhaba!" yanıtını gönder. tamamdır.` · `web sunucusunu 8080 numaralı kapıda başlat.` · `web sunucusunu durdur.`
- **WebSocket (5E):** `"ws://..." adresine WebSocket bağlantısı kur, bağlantıyı ws olarak aklında tut.` · `ws bağlantısına "selam" gönder.` · `ws bağlantısından mesaj al, sonucu m olarak aklında tut.` · `ws bağlantısını kapat.`
- **Veritabanı / SQLite (5F):** `veritabanına "uygulama.db" dosyası üzerinden bağlan, bağlantıyı db olarak aklında tut.` · `db üzerinde "SQL" komutunu p parametreleriyle çalıştır.` · `db üzerinde "SELECT ..." sorgusunu sorgula, sonucu satirlar olarak aklında tut.` · `db üzerinde işlemi başlat.` / `onayla.` / `geri al.` · `db veritabanını kapat.`
  - *Güvenlik Sınırı:* SQL metni çalışma zamanında doğrudan SQLite'a iletilir (`AssertSqlSafe` yalnızca SQLx tip işaretidir, kaçış uygulamaz). Kullanıcı verileri metin birleştirme (`"{değer}"`) yerine her zaman `?` yer tutucusu ve `parametreleriyle` üzerinden bağlanmalıdır.
- **WebAssembly (5G):** `kadir derle program.ak --hedef wasm -o program.wasm` (`.wasm`, `.js` ve `.html` üretir).

## 18. Masaüstü, mobil arayüz ve yaşam döngüsü (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 6)
- `bir masaüstü uygulaması oluştur: ... pencereyi göster. tamamdır.` / `bir mobil uygulama oluştur: ... uygulamayı başlat. tamamdır.`
- Pencere: `uygulamanın adını "Ad" yap.`, `başlığı "Başlık" olsun.`, `genişliği 800 olsun.`, `yüksekliği 600 olsun.`
- Bileşenler: `"Merhaba" yazısı ekle.`, `"Kaydet" düğmesi ekle.`, `"not" metin alanı oluştur, ipucu "..." olsun.`, `"Onay" onay kutusu ekle.`, `"Mesaj" mesajını göster.`
- Olaylar ve yaşam döngüsü: `"Kaydet" düğmesine tıklandığında: ... tamamdır.`, `uygulama açıldığında:`, `uygulama arka plana geçtiğinde:`, `uygulama tekrar açıldığında:`, `uygulama kapatıldığında:`
- Metin alanı okuma: `yazi, "not" metin alanındaki yazı olsun.`

## 19. Oyun geliştirme (Durum: Uygulandı · Test edildi · Native doğrulandı — Aşama 7)
- `bir oyun oluştur: ... oyun her karede: ... tamamdır. oyunu başlat. tamamdır.`
- Pencere: `pencerenin başlığı "..." olsun.`, `pencerenin genişliği 1280 olsun.`, `pencerenin yüksekliği 720 olsun.`
- Varlıklar: `oyuncu oluştur: konumu 100 ve 300 olsun. boyutu 50 ve 50 olsun. rengi mavi olsun. tamamdır.`
- Çizim ve hareket: `ekranı koyu gri renkle temizle.`, `oyuncuyu çiz.`, `"..." yazısını ekrana çiz.`, `oyuncuyu sağa doğru 200 * geçen_süre kadar hareket ettir.`
- Girdi, çarpışma ve ses: `klavyede sağ ok basılı mı?`, `oyuncu ile duvar çarpışıyor mu?`, `"puan.wav" sesini çal.`, `oyunu durdur.`

## 20. Kullanıcı tanımlı türler (kayıtlar) ve modüller (Durum: Uygulandı · Test edildi · Linux x86-64 Native doğrulandı — Aşama 8; Wasm kayıt desteği ertelendi)
- Tür tanımı: `kişi diye bir tür tanımla: ad metin türünde olsun. yaş tam sayı türünde olsun. tamamdır.`
- Kayıt oluşturma: `kadir diye bir kişi oluştur: adı "Kadir" olsun. yaşı 25 olsun. tamamdır.`
- İç içe kayıt ve zincirli erişim: `kadir'in adresinin şehrini de.` ve `kadir'in adresinin ilçesi artık "Beşiktaş" olsun.`
- Değer semantiği (RC+COW) ve yapısal eşitlik: `kişi2, kişi1 olsun.` ve `kişi1 kişi2'ye eşit mi?`
- Modüller ve dışa aktarma: `matematik kütüphanesini kullan.`, `araçlar/matematik kütüphanesini kullan.`, `topla işini dışarıya aç.`, `kişi türünü dışarıya aç.`, `matematik kütüphanesindeki topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.`
- **Kapsam sınırı:** Kayıtlar ve çok dosyalı modüller Cranelift native ELF üzerinde doğrulandı; WebAssembly (`wasm.rs`) arka ucunda kayıt desteği henüz uygulanmamıştır (ertelendi).

## 21. Durumlar (Enum ve ADT) (Durum: Uygulandı · Test edildi · Linux x86-64 Native doğrulandı — Aşama 12B)
```kadir
durum Renk:
    Kırmızı
    Rgb(r: tam sayı, g: tam sayı, b: tam sayı)
tamamdır.

durum Şekil:
    Nokta
    Daire(yarıçap: ondalıklı sayı)
    Dikdörtgen(genişlik: ondalıklı sayı, yükseklik: ondalıklı sayı)
    Renkli(renk: Renk, etiket: metin)
tamamdır.

s1 Şekil::Daire(yarıçap: 2.5) olsun.
s2 Şekil::Dikdörtgen(3.0, 4.0) olsun.
s3 Şekil::Nokta olsun.

s4 diye bir Şekil'in Renkli durumunu oluştur:
    renk'i Renk::Rgb(r: 10, g: 20, b: 30) olsun.
    etiket'i "güneş" olsun.
tamamdır.
```
- **Sözdizimi:** `durum AD [tanımla]: ... tamamdır.` ile bir veya daha fazla durum (parametresiz veya `alan: tür` biçiminde veri taşıyan) tanımlanır. Değer oluşturmak için hem `DURUM::VARYANT(...)` ifadesi (konumsal veya adlandırılmış argümanlarla) hem de `AD[,] [diye bir] [MODÜL kütüphanesindeki] DURUM'un VARYANT durumunu oluştur[: ... tamamdır. | .]` deyimi desteklenir.
- **Modül ve kayıt uyumu:** `AD türünü dışarıya aç.` hem kayıtları hem durumları dışa aktarır. Durum türleri kayıt alanlarında, listelerde, sözlüklerde, iş parametrelerinde ve dönüş değerlerinde kullanılabilir; yapısal eşitlik (`eşit mi` / `farklı mı`) desteklenir.
- **Bellek yönetimi:** `KadirDurum` (`TUR_DURUM = 7`) RC + COW değer semantiği ile yönetilir; `KADIR_LEAK_CHECK=1` altında sıfır sızıntı doğrulanmıştır.

## 22. Desen Eşleme (`eşle`) (Durum: Uygulandı · Test edildi · Linux x86-64 Native doğrulandı — Aşama 12C)
```kadir
şekil eşle:
    Şekil::Nokta =>
        "Bu bir nokta." de.
    Şekil::Daire(yarıçap) =>
        yarıçap de.
    Şekil::Dikdörtgen(genişlik: g, yükseklik: y) =>
        g * y de.
    Şekil::Renkli(Renk::Rgb(k, y, m), etiket) =>
        etiket de.
    _ =>
        "Diğer şekil." de.
tamamdır.
```
- **Eksiksiz durum kontrolü (Exhaustiveness):** Derleyici Maranget desen matrisiyle `eşle` bloğunun tüm durumları ve iç içe varyantları kapsayıp kapsamadığını derleme zamanında denetler. Eksik durum varsa (`Renk::Mavi` gibi) eksik varyant adlarını Türkçe hata mesajıyla bildirir (`K0387`).
- **Ulaşılamayan kollar (`K0386`):** `_` sonrasında gelen veya önceki kollar tarafından zaten kapsanan yinelemeli desenler derleme hatası verir.
- **Kapsam ve bellek:** Her kol kendi izole kapsamına sahiptir; bağlanan değişkenler kol dışında erişilemez (`K0301`) ve dış değişkenleri gölgeleyemez (`K0304`). İncelenen ifade (`scrutinee`) yalnızca bir kez değerlendirilir ve COW değer semantiği korunur.

## 23. `Seçenek[T]` ve `Sonuç[T, H]` (Durum: Uygulandı · Test edildi · Linux x86-64 Native doğrulandı — Aşama 12D)
```kadir
s1 Seçenek::Var(42) olsun.
s2 Seçenek[tam sayı]::Yok olsun.

s1 eşle:
    Seçenek::Var(değer) =>
        değer de.
    Seçenek::Yok =>
        0 de.
tamamdır.

r1 Sonuç[tam sayı, metin]::Başarılı(100) olsun.
r2 Sonuç[tam sayı, metin]::Başarısız("geçersiz") olsun.

r2 eşle:
    Sonuç::Başarılı(d) =>
        d de.
    Sonuç::Başarısız(hata) =>
        hata de.
tamamdır.
```
- **Parametrik ADT Çekirdeği:** `Seçenek[T]` (`Var(değer: T)`, `Yok`) ve `Sonuç[T, H]` (`Başarılı(değer: T)`, `Başarısız(hata: H)`) yerleşik parametrik `durum` şablonları olarak `kadir-sema` aşamasında somut `Ty::Enum(id)` türlerine monomorphize edilir.
- **`yok` Kuralı:** `yok` değeri genel bir boş referans olarak açılmamıştır (`x yok olsun.` reddedilir); isteğe bağlı değerler `Seçenek[T]` ile modellenir.
- **Tür Çıkarımı ve Açık Tür Argümanı:** `Seçenek::Var(42)` gibi tek argümanlı kurucularda `T` çıkarılır; `Seçenek[tam sayı]::Yok` ve `Sonuç[tam sayı, metin]::Başarılı(100)` gibi durumlarda tür argümanları açık yazılır. `eşle` kollarında `Seçenek::Var(x)` / `Sonuç::Başarılı(d)` yazmak yeterlidir.

## 24. Closure'lar (Anonim İşler) ve Yüksek Dereceli İşler (Durum: Uygulandı · Test edildi · Linux x86-64 Native doğrulandı — Aşama 12E)
```kadir
topla diye bir iş oluştur: a ve b sayıları al.
    a + b sonucunu geri ver.
tamamdır.

değişken çarpan 3 olsun.
üç_katı bir iş olarak x tam sayı alıp x * çarpan sonucunu veren iş olsun.
çarpan artık 99 olsun.

üç_katı işini 4 ile yap, sonucu son1 olarak aklında tut.
son1 de.   // 12 (yakalama anındaki değer korunur)

sayılar [1, 2, 3, 4, 5] olsun.
sayılar'ı (x alıp x 2'den büyük) ile süz, sonucu büyükler olarak aklında tut.
büyükler'i (x alıp x * 10) ile dönüştür, sonucu onluklar olarak aklında tut.
onluklar'ı 0 başlangıcıyla topla işi ile katla, sonucu toplam olarak aklında tut.
```
- **Söz dizimi:** Tek satırlı (`bir iş olarak ... alıp ... sonucunu veren iş`), kısa koleksiyon formu (`(x alıp ...)` / `(x tam sayı alıp ...)`), çok satırlı (`AD bir iş olarak ... alıp: ... tamamdır.`) ve isimli iş referansı (`AD işi`).
- **Değerle yakalama:** Closure yalnızca tanımlandığı noktada görünür olan dış değişkenleri **değerle** yakalar; yakalanan değişken sonradan `artık` ile güncellense bile closure'ın kopyası değişmez. Closure içinden yakalanan değişken değiştirilemez (`K0395`). İsimli `diye bir iş oluştur:` gövdeleri izole kalır.
- **Yüksek dereceli işler ve tür notasyonu:** İş değerleri parametre/dönüş olarak aktarılabilir (`(tam sayı, tam sayı -> tam sayı)`, dönüşsüz için `(tam sayı -> yok)`). `süz`, `dönüştür` ve `katla` eager çalışır ve girdi listesini değiştirmez. İş değerleri doğrudan yazdırılamaz (`K0394`) ve karşılaştırılamaz (`K0393`).

## 25. Kullanıcı Tanımlı Genel Türler ve Genel İşler (Aşama 12F-A ✅, 12F-B ✅)
```kadir
Kutu[T] diye bir tür tanımla:
    değer T türünde olsun.
    etiket metin türünde olsun.
tamamdır.

durum BağlıListe[T]:
    ListeBos
    Dugum(deger: T, sonraki: BağlıListe[T])
tamamdır.

k1 diye bir Kutu[tam sayı] oluştur:
    değer 42 olsun.
    etiket "sayı" olsun.
tamamdır.

// Alanlardan tam tür çıkarımı:
k2 diye bir Kutu oluştur:
    değer "merhaba" olsun.
    etiket "yazı" olsun.
tamamdır.

bl BağlıListe[tam sayı]::Dugum(10, BağlıListe[tam sayı]::ListeBos) olsun.
```
- **Desteklenen biçimler:** Tek ve çoklu tür parametreli kayıtlar (`Kutu[T]`, `Çift[A, B]`), parametrik enum'lar (`durum SonucKutusu[T, H]`), iç içe türler (`Kutu[Kutu[metin]]`, `DiziKutusu[Seçenek[tam sayı]]`) ve sonlu özyinelemeli/karşılıklı özyinelemeli ADT'ler (`BağlıListe[T]`).
- **Korumalar:** Sürekli büyüyen tür zinciri (`A[T] -> A[Kutu[T]]`) `K0355`, `MAX_TYPE_DEPTH = 16` sınırı `K0348`, eksik tür çıkarımı `K0389` ve yanlış argüman sayısı `K0388` ile reddedilir.

## 26. Harici paketler (Aşama 9F ✅) ve sonraya bırakılanlar ⏳
- **Harici paket kullanımı (Uygulandı · Test edildi · Linux x86-64 Native doğrulandı):**
  - Tireli paketler ve alt modüller tırnaklı yazılır ve `olarak` takma adı zorunludur: `"ornek-matematik" kütüphanesini mat olarak kullan.`, `"ornek-matematik/vektor" kütüphanesini vektor olarak kullan.`
  - Tire içermeyen tek adlı paketlerde takma ad isteğe bağlıdır: `matematik kütüphanesini kullan.` veya `matematik kütüphanesini mat olarak kullan.`
  - Tırnaksız tireli paket adları (`ornek-matematik kütüphanesini kullan.`) sözdizimi hatası (`K0301`) verir.
  - Doğrudan `kadir.toml` bağımlılığı olmayan geçişli paketler ve paketin `[moduller]` bölümünde açıkça bildirilmeyen alt modüller reddedilir.
  - `kadir paket ekle/kur/kaldır/güncelle/listele/bilgi/denetle/temizle` CLI komutları Aşama 9G ile tamamlanmıştır (üretim deposu ve anahtarı henüz bulunmadığından çevrimiçi akışlar yerel HTTPS test deposuyla doğrulanmıştır; üretim bağlantısı kapalı tutulur).
- **Genel işler (`iş[T]`, Aşama 12F-B ✅):**
  - `kutula[T] diye bir iş oluştur: x T değeri al. ... tamamdır.` ve `çiftle[A, B]`, `kopyala_liste[T]`, `kutudan_seceneğe[T]` gibi genel işler argümanlardan otomatik tür çıkarımı veya açık tür argümanı (`bos_secenek[tam sayı] işini yap`) ile çalışır.
  - Birinci sınıf genel iş değerleri (`kutula[tam sayı] işi` veya bağlamsal `kutula işi`) mevcut `KadirKapama` altyapısıyla `süz`/`dönüştür`/`katla` içinde ve closure parametresi olarak aktarılır.
  - Çelişkili tür çıkarımı `K0390`, eksik çıkarım `K0389`, yanlış tür argümanı sayısı `K0388`, büyüyen özyinelemeli zincir ve derinlik sınırı `K0348` ile reddedilir.
- **Diğer ertelenenler:** Özellik/trait sistemi (12F-C) ve modüller arası tam generic dışa aktarım (12F-D) sonraki alt aşamalara bırakılmıştır (`tür[T]`, `durum[T]` 12F-A'da; `iş[T]` 12F-B'de uygulanmıştır).
