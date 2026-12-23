---
title: "Listeler ve Sözlükler"
description: "Listeler, Türkçe sıralama, sözlükler ve COW değer semantiği."
---

```kadir title="koleksiyonlar.ak"
meyveler boş liste olsun.
meyvelere "elma" ekle.
meyvelere "armut" ekle.
meyveleri sırala.

yedek, meyveler olsun.
meyvelere "muz" ekle.
# COW değer semantiği sayesinde yedek değişmez.

puanlar boş sözlük olsun.
puanlar["Kadir"] 100 olsun.
puanlar["Kadir"] de.
```
