# Türkçe Ek Sistemi (Biçimbilim) Tasarımı

## 1. Kapsam ve ilke
- Çözümlenen: **kullanıcının verdiği adlar** (değişken/iş adları), **sayılar**, **sıra sayıları**. Kılavuzdaki sabit sözcükler (`dosyasını`, `elemanı`, `içeriğini`, `sayısı`) **tam yüzey biçimleriyle** sözlükte tutulur; çözümlenmez.
- **Sonlu, kural tabanlı, tahminsiz.** Olasılık, YZ, Zemberek yok. Sonuç yalnızca (yüzey biçim, kapsamdaki adlar, kalıbın beklediği dilbilgisel rol) üçlüsünün saf fonksiyonudur.
- Kuralı bilinen yerde **katı**: yanlış ünlü uyumu hatadır ve doğrusu önerilir.
- Kural dışı sözcük için **kaçış kapısı: kesme işareti**.

## 2. Desteklenen ekler (0.1)
| Ad | Biçim | Örnek | Kalıpta kullanıldığı yer |
|---|---|---|---|
| Yönelme (dative) | -(y)A | listeye, yaşa | `LİSTEye ekle`, `ADa`... |
| Belirtme (accusative) | -(y)I | meyveyi, yaşı | `yaşı artır`, `listeyi sırala`, `notları … yaz` |
| Bulunma (locative) | -DA | listede, kitapta | `listede X var mı?` |
| Ayrılma (ablative) | -DAn | listeden, evden, 18'den | `listeden X çıkar`, karşılaştırma `18'den büyük` |
| İlgi (genitive) | -(n)In | listenin, meyvelerin | `listenin eleman sayısı`, `listenin her birini` |
| Araç (instrumental) ✏️ | -(y)lA | 20'yle | iş çağrısı (D-10'a bağlı) |
| Çoğul | -lAr | — | **değişken başvurusunda çözülmez** (bkz. 3.2) |
| İyelik (3. tekil) | -(s)I | elemanı | yalnızca sabit sözcüklerde; kullanıcı adlarında **yok** (belirsizlik: `yaşı` belirtme mi iyelik mi?) |
Gösterim: A=a/e, I=ı/i/u/ü, D=d/t.

## 3. Çözümleme algoritması (kullanıcının 8 adımına uygun)
```text
girdi: yüzey biçim w, beklenen rol R (ör. YÖNELME), kapsam S
1. w'yi NFC yap; görüntüleme biçimi KORUNUR.
2. Kesmeli mi? (ad'ek) → kök ve ek AÇIKTIR; 6'ya atla (kök kapsamda aranır).
3. Kesmesiz: anahtar = türkçe_küçült(w).
4. TAM EŞLEŞME: anahtar ∈ S ise aday {kök=w, ek=yok, rol=YALIN}.
5. EK ZİNCİRİ: w'nin her sonekine (uzunluk 1..4) için: kalan kök k adayı üret:
     a) k              (düz)
     b) ünsüz sertleşmesi geri al: b→p, c→ç, d→t, ğ→k, g→k  (yumuşama geri alma)
     c) ünlü düşmesi geri al: …CC + ünlü-ek ⇒ …CVC  (V ∈ {ı,i,u,ü} uyuma göre)
     d) kaynaştırma harfi (y, n) at
   Her aday için: k ∈ S ise ve ileri_üret(k, ek) == w ise ADAYA EKLE.
6. Rol süzgeci: yalnızca beklenen rol R'ye sahip adaylar kalır.
7. Tip süzgeci: kök değişkeninin türü, kalıbın istediği türe uymalı (ör. `ekle` → Liste).
8. Sonuç: tam 1 aday → kabul. 0 aday → "yakın öneri" + hata. ≥2 aday → "belirsiz" hatası.
```
**3.1 İleri üretim `ileri_üret(kök, ek)`** deterministik tek fonksiyondur ve tablolarla yazılır (hem çözümleme doğrulaması hem hata önerisi için). Çıktı **tek** yüzey biçimdir; böylece `listeye` doğru, `listeya` yanlıştır.
**3.2 Çoğul:** `meyveler` tanımlı bir ad olarak yalın eşleşir. `meyvelere` = `meyveler`+`e`. `meyve`+`ler`+`e` okuması **üretilmez**; aksi hâlde `meyve` ve `meyveler` birlikte tanımlıyken her şey belirsiz olurdu. Çoğul eki yalnızca *sözlüğe kayıtlı kalıp sözcükler* içinde (ör. `sayıları` iş başlığında, D-10) görünür.

## 4. Belirsizlik kuralları
- **B1** `yaş` ve `yaşı` ikisi de değişken ise `yaşı` her kullanımda **hata**: "Kullandığın `yaşı` kelimesini hem `yaşı` hem `yaş` değişkeniyle eşleştirebiliyorum. Değişken adlarından birini değiştirmeni öneririm." Çözüm kapsama bakar: değişken sonradan tanımlandıysa önceki kullanımlar etkilenmez (belirleyici sıra: kaynak sırası).
- **B2** `kitap` ve `kitab` birlikte tanımlıysa `kitabı` belirsiz.
- **B3** Tanımlama cümlesinde (`AD … olsun`) ad **yalın** olmalı; `listeye 5 olsun.` ayrı kalıp (`erişim`) değilse hata: "`listeye` yalın değil; ek almış bir kelimeyi değişken adı yapamazsın."
- **B4** Yeni bir ad, kapsamdaki başka bir adın **ek almış biçimi** ise (ör. `yaşı` varken `yaş`; `listeye` ve `liste`) tanımlama sırasında **uyarı**.

## 5. Büyük/küçük harf ve Unicode (Türkçe I/İ)
Tanımlayıcı **anahtarı** = `NFC(w)` sonra Türkçe küçültme: `I→ı`, `İ→i`, diğer harfler Unicode küçültme. Görüntü adı kaynakta yazıldığı gibi tutulur ve hata mesajlarında bu görünür.
| a | b | eşit mi | neden |
|---|---|---|---|
| isim | İSİM | **evet** | İ→i, S→s, İ→i, M→m |
| isim | iSİm | evet | |
| ISIM | ısım | **evet** | I→ı |
| isim | ISIM | **hayır** | ISIM→ısım ≠ isim |
| isim | ısım | **hayır** | i ≠ ı |
| `I`+U+0307 (ayrışık İ) | İ | evet | NFC önce birleştirir |
Metin değerlerinin (`"…"`) içeriği **asla** dönüştürülmez. Ayrılmış sözcükler aynı kuralla karşılaştırılır (`DE`, `De`, `de` aynıdır; `Tamamdır.` kabul).
**Ek harfleri** büyük yazılırsa (`LİSTEYE`) aynı küçültme ile çözülür. `ß`, `ŉ` gibi özel Unicode küçültmeleri tanımlayıcılarda desteklenmez (yalnızca harf `L*` + `_` + rakam).
**Sayı** `'` sonrası ek: `18'DEN` kabul (küçültme sonrası).

## 6. Ses olayları: tablo
| Olay | Kural | Örnek | Belirleyicilik |
|---|---|---|---|
| Büyük ünlü uyumu | son ünlü arka (a ı o u) → a; ön (e i ö ü) → e | listeye / yaşa | tam kural |
| Küçük ünlü uyumu (4'lü) | a,ı→ı · e,i→i · o,u→u · ö,ü→ü | yaşı, listeyi, okul→okulu, gül→gülü | tam kural |
| Ünsüz benzeşmesi | sert ünsüzden (ç f h k p s ş t) sonra D→t | kitapta, evden, ağaçtan | tam kural |
| Kaynaştırma y | ünlü + ünlü ek → araya y | meyveyi, listeye | tam kural (dative/accusative) |
| Kaynaştırma n | ilgi eki ünlüden sonra -nIn | listenin | tam kural |
| Ünsüz yumuşaması p→b ç→c t→d k→ğ | çok heceli ad + ünlüyle başlayan ek | kitap→kitabı, ağaç→ağacı, çocuk→çocuğu | **sözlüksel istisna listesi** (hukuk→hukuku, tahmin?…) ; tek hece: yumuşamaz (top→topu) ama istisnalar (ip→ipi…) listede |
| Ünlü düşmesi | omuz→omzu, şehir→şehri, ağız→ağzı, burun→burnu, akıl→aklı | | **yalnızca liste**; listede yoksa → kesme önerisi |
| Ünlü uyumu istisnası (ince -l/-t) | saat→saate, rol→rolü, harf→harfi, kalp→kalbi, hal→hali | | **yalnızca liste** |
| `su` | su→suyu, suya, sunun→ **suyun** | | liste |
| Sayılar | okunuşun son sesine göre: 18→“sekiz” → `18'den`; 5→“beş” → `5'e`, `5'ten`, `5'i`; 6→“altı” → `6'ya`; 3→“üç” → `3'ten`; 4→“dört” → `4'ü` | | tam tablo (0–9 + on/yirmi/…/yüz/bin/milyon) |
| Sıra sayısı | ünlüden sonra -ncI, ünsüzden sonra -IncI: 2'nci, 6'ncı, 1'inci, 3'üncü | | tam tablo |
Lexicon dosyası: `crates/kadir-morphology/data/istisnalar.tsv` (başlangıç ≲150 sözcük, her biri test edilir). Kullanıcı projesinde `kadir.toml` içinde `[sözlük]` ile eklenebilir ⏳.
**Bilinmeyen sözcük politikası (D-26, ONAYLI):** İstisna listesinde olmayan bir adın sonu `p ç t k` ise veya ünlü düşmesi mümkün olabilecek biçimdeyse (…CVC, son hece dar ünlü) ve ünlüyle başlayan ek **kesmesiz** yazılmışsa, motor **tahmin etmez**: düz biçimi (`kitap`+`ı` → `kitapı`) ve yumuşamış biçimi (`kitabı`) **kendiliğinden kabul etmez**. Yalnızca (a) listede açıkça `yumuşar`/`yumuşamaz`/`düşer` etiketi varsa o kural, (b) kesmeli yazımda (`kitap'ı`) kök açık olduğundan kabul edilir. Aksi hâlde hata: "`sepet` kelimesine ek yazarken kökü anlayamadım (sepedi mi, sepeti mi?). Kesme işaretiyle yaz: `sepet'i`." Sonuç: sessiz yanlış çözümleme yok.
**Rakamla biten adlar (D-25):** `oyuncu1`, `ürün2026`, `sayı10` geçerli adlardır. Okunuşu belirsiz olduğundan ek alırlarken **kesme zorunludur**: `oyuncu1'e`, `ürün2026'yı` (ek, rakamın okunuşuna değil, serbestçe kullanıcının yazdığı eke göre denetlenir: kök açık olduğu için yalnızca ek ailesi denetlenir; ünlü uyumu uyarısı verilir).
~~**Her sözcüğe genel kural zorlanmaz**: (Eski taslak "listede olmayan çok heceli adlar yumuşatılır" diyordu; **iptal**, yerine yukarıdaki D-26 geçerli.)~~

## 7. Kesme işareti
- Özel adlar ve sayılar için standart (`Ankara'dan`, `18'den`).
- Ortak adlarda de **kaçış kapısı**: `kitap'ı`. Bu durumda yumuşama/düşme kuralı **uygulanmaz**, kök açıkça `kitap`'tır, ek yalnızca **bir ek ailesine** ait olmalı (yönelme: `a|e|ya|ye` … tüm uyum biçimleri), yanlış ünlü uyumu uyarıdır (hata değil), çünkü istisna olabilir.
- `'` ve `’` aynı; `"` ile karışmaz.

## 8. Test matrisi (Aşama 1'den itibaren otomatik)
- `isim, İSİM, ISIM, ısım` eşitlik/eşitsizlik matrisi (yukarıdaki tablo).
- `listeye listeyi listede listeden listenin` (kök `liste`) + `meyvelere meyveleri meyvelerde meyvelerden meyvelerin` (kök `meyveler`).
- `kitap→kitabı kitapta kitabın`; `ağaç→ağacı ağaçtan`; `çocuk→çocuğu çocukta`; `Ankara'dan`; `18'den 5'e 6'ya 3'ten 2'nci`.
- Belirsizlik: `yaş`+`yaşı`; `kitap`+`kitab`.
- Negatif: `listeya`, `listede` (yanlış ek: `listete`), `yaşe`.
- Unicode: ayrışık `İ`, `ı` karışması, farklı apostrof, Türkçe harfli çok baytlı sütun konumları.
