# KADİR Vizyon Belgesi

> **Kullanıcı konuşsun, KADİR anlasın, bilgisayar çalıştırsın.**

## 1. Amaç
İnsanların bir işi karşısındaki kişiye anlatır gibi yazdığı, ama derleyici tarafından **tek anlamlı** ve **deterministik** ayrıştırılan, **yerel makine koduna** derlenen genel amaçlı dil.

## 2. Altı değişmez ilke
1. **Cümle kalıbı = tek anlam.** Her kalıbın tam bir anlamı vardır. Birden fazla yorum → hata (tahmin yok).
2. **Kapalı kalıp kümesi.** Serbest Türkçe anlaşılmaz; yalnızca Dil Kılavuzu'ndaki kalıplar geçerlidir. Bu bir kusur değil, *tasarım*dır (Attempto Controlled English çizgisi).
3. **Teknik ayrıntı gizli.** Dosya tanıtıcısı, kodlama, bellek ayırma kullanıcıya görünmez.
4. **Yerel, çevrimdışı, deterministik.** Çalışma ve derleme sırasında YZ, ağ, bulut yok. Aynı girdi → aynı çıktı.
5. **Gerçek native çıktı.** Python/yorumlayıcı bağımlılığı yok.
6. **Türkçe hata mesajı, ilk günden.** Her aşama satır/sütun taşır.

## 3. "Doğal" ile "kesin" arasındaki denge (mühendislik tespiti)
Doğallık ve kesinlik çekişir. Karşılaştığımız her çatışmada sırayla şu kural uygulanır:
1. Kesinlik kaybedilmez.
2. Kullanıcıya okunduğunda bir Türkçe cümle gibi duran en kısa kalıp seçilir.
3. Doğal ama belirsiz bir kalıp varsa, *aynı havayı koruyan* belirsizliksiz bir alternatif önerilir (ör. sıra sayısı için `2.` yerine `2'nci`).

## 4. Kapsam dışı (şimdilik, bilinçli)
- Serbest Türkçe anlama / çok anlamlı cümleleri "akıllıca" çözme.
- Eylem çekimi (`ekler misin`, `ekleyelim`): yalnızca kalıptaki biçimler. (Bkz. GRAMMAR §Fiil)
- Türkçe dışı kaynak metin, sağdan sola yazı, bölgesel ağız.
- Sıfırdan pencere sistemi/oyun motoru (Aşama 6–7'de mevcut teknolojilere bağlanılır).

## 5. Başarı ölçüsü (ilk anıt taşı)
Bu tek satır, Python olmadan çalışan bir ELF dosyasına derlenmelidir ve çıktısı `Merhaba KADİR!` olmalıdır:
```text
yaş 20 olsun. yaş 18'den büyük mü? öyleyse: "Merhaba KADİR!" de. değilse: "Henüz büyümemişsin." de. tamamdır.
```
Bu cümleler boşluk ve satır sonuna duyarlı **değildir** (blok sınırı `:` ve `tamamdır.` ile belirlenir, girinti anlamsızdır); tek satır da çok satır da aynı programdır.

## 6. Mühendis itirazları (tasarımı etkileyen)
Ayrıntılar DECISIONS.md'dedir; burada özet:
- `olsun` hem tanım hem atama → kesin kural şart (D-02).
- `2.` sıra sayısı cümle noktasıyla çakışır → `2'nci` (D-04).
- Serbest işlev başlığı (`iki sayıyı topla diye bir iş…`) gramer patlatır → sabit kalıp (D-10).
- Yalnızca kodu *çalışırken* yakalayan "dene" yapısı hata gizlememeli → yalnızca tanımlı çalışma zamanı hataları (D-13).
- Dilde şu özellikler istenen listede yok ama **sonradan eklemek yeniden yazım gerektirir**: kayıt/tür tanımı, `dur/geç` (döngü kesme), metin içine değer yerleştirme, modüller, eşzamanlılık güvenliği, sıralama/kolasyon. Hepsi tasarıma baştan yer ayrılarak dahil edildi (D-14…D-17).
