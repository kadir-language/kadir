---
title: "Koşullar ve Döngüler"
description: "Koşul blokları, soru eki uyumu ve döngü denetimi."
---

## Koşullar

Soru ekleri (`mı`, `mi`, `mu`, `mü`) kendinden önceki sözcüğün son ünlüsüne uymak zorundadır.

```kadir title="kosul.ak"
yaş 20 olsun.

yaş 18'den büyük mü? öyleyse:
    "Hoş geldin!" de.
değilse:
    "Giremezsin!" de.
tamamdır.
```

## Döngüler

```kadir title="dongu.ak"
sayı 1 olsun.
5 kere şunu yap:
    sayı de.
    sayıyı 1 artır.
tamamdır.

sayı 10'dan küçük olduğu sürece şunu yap:
    sayı 8'e eşit mi? öyleyse:
        döngüden çık.
    tamamdır.
    sayıyı 1 artır.
tamamdır.
```
