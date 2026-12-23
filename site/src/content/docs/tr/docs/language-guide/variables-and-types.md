---
title: "Değişkenler ve Türler"
description: "Değişken tanımlama, güncelleme ve temel veri türleri."
---

Değişkenler `olsun.` ile tanımlanır, `artık ... olsun.` ile güncellenir.

```kadir title="degiskenler.ak"
isim "Kadir" olsun.
yaş 25 olsun.
oran 3.5 olsun.
aktif doğru olsun.

yaş artık 26 olsun.
"Merhaba {isim}, yaşın {yaş}." de.
```

- **Bölme:** `/` her zaman ondalıklı sonuç verir (`30 / 20` $\to$ ekranda `1,5`), `//` aşağı yuvarlayarak tam bölme yapar, `%` kalanı verir.
- **Gösterim:** Ondalıklı sayılar ekranda Türkçe virgül (`3,5`) ile gösterilir; kaynak kodda ve dosya/JSON çıktısında `.` (`3.5`) kullanılır.
