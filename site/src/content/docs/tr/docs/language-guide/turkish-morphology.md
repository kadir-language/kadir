---
title: "Türkçe Ek Sistemi"
description: "KADİR ek çözümleme, ünlü uyumu ve Unicode kuralları."
---

`kadir-morphology` ayrıştırma sonrasında çalışarak şunları çözer:

- **Hâl ve iyelik ekleri:** `sayıyı`, `listenin`, `kişinin yaşı`, `adresinin ilçesi`.
- **Kesme işaretleri:** `18'den`, `kadir'in`.
- **Katı ünlü uyumu:** Soru cümlelerinde `mı/mi/mu/mü` uyumunu zorunlu kılar.
- **Unicode NFC ve grafem kümeleri:** Metin uzunluğu `unicode-segmentation` ile görünen karakterler üzerinden ölçülür.
