---
title: "Fonksiyonlar ve Özyineleme"
description: "İş tanımlama, parametreler, değer döndürme ve özyineleme."
---

İşler (`iş`) adlandırılmış parametreler alır ve `sonucunu geri ver.` ile değer döndürür.

```kadir title="isler.ak"
topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.

topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
toplam de.
```

Özyinelemeli çağrılar derinlik koruması ve derleme zamanı monomorphization ile desteklenir.
