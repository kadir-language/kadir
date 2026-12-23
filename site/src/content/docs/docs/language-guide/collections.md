---
title: "Lists & Dictionaries"
description: "Lists, Turkish sorting, dictionaries, and COW value semantics."
---

```kadir title="koleksiyonlar.ak"
meyveler boş liste olsun.
meyvelere "elma" ekle.
meyvelere "armut" ekle.
meyveleri sırala.

yedek, meyveler olsun.
meyvelere "muz" ekle.
# yedek remains ["armut", "elma"] due to COW value semantics.

puanlar boş sözlük olsun.
puanlar["Kadir"] 100 olsun.
puanlar["Kadir"] de.
```
