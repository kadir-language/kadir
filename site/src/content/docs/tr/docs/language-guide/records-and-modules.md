---
title: "Kayıtlar ve Modüller"
description: "Kullanıcı tanımlı türler, iç içe kayıtlar ve modüller."
---

```kadir title="kayitlar.ak"
kişi diye bir tür tanımla:
    ad metin türünde olsun.
    yaş tam sayı türünde olsun.
tamamdır.

kadir diye bir kişi oluştur:
    adı "Kadir" olsun.
    yaşı 25 olsun.
tamamdır.

kadir'in yaşı artık 26 olsun.
kadir'in adını de.
```

Modüller `dışarıya aç.` ile sembolleri dışa aktarır ve `modul kütüphanesini ad olarak kullan.` ile içe aktarılır.

## Durumlar ve Cebirsel Veri Türleri (`durum`)

```kadir title="durumlar.ak"
durum Şekil:
    Nokta
    Daire(yarıçap: ondalıklı sayı)
    Dikdörtgen(genişlik: ondalıklı sayı, yükseklik: ondalıklı sayı)
tamamdır.

s1 Şekil::Daire(yarıçap: 2.5) olsun.
s2 Şekil::Dikdörtgen(3.0, 4.0) olsun.
s3 Şekil::Nokta olsun.

s4 diye bir Şekil'in Daire durumunu oluştur:
    yarıçap'ı 5.0 olsun.
tamamdır.
```

Durum türleri parametresiz ve veri taşıyan seçenekleri, iç içe durumları, kayıt alanlarını, liste/sözlükleri, yapısal eşitliği ve modül dışa aktarımını (`Şekil türünü dışarıya aç.`) destekler.
