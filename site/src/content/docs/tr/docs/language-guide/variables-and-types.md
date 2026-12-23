---
title: "Değişkenler ve Türler"
description: "Değişken tanımlama, güncelleme ve temel veri türleri."
---

Değiştirilebilir değişkenler `değişken` (veya geriye dönük uyumluluk için doğrudan `olsun.`) ile tanımlanır, `artık ... olsun.` ile güncellenir. Yeniden atanamayan ve mutasyona kapalı bağlar `sabit` ile tanımlanır:

```kadir title="degiskenler.ak"
sabit pi 3.14159 olsun.
değişken yaş 25 olsun.
isim "Kadir" olsun.
oran 3.5 olsun.
aktif doğru olsun.

artık yaş 26 olsun.
yaş artık 27 olsun.
"Merhaba {isim}, yaşın {yaş}." de.
```

- **Bölme:** `/` her zaman ondalıklı sonuç verir (`30 / 20` $\to$ ekranda `1,5`), `//` aşağı yuvarlayarak tam bölme yapar, `%` kalanı verir.
- **Gösterim:** Ondalıklı sayılar ekranda Türkçe virgül (`3,5`) ile gösterilir; kaynak kodda ve dosya/JSON çıktısında `.` (`3.5`) kullanılır.
