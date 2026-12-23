---
title: "Bellek Modeli (RC + COW)"
description: "Referans sayımı, yazma anında kopyalama ve sızıntı denetimi."
---

Değerler (metin, liste, sözlük, kayıt ve `durum` enum ADT'leri) deterministik RC + COW semantiği kullanır. Parametresiz enum seçenekleri ek veri dizisi ayırmaz. Çıkışta sıfır canlı nesne doğrulaması için ikiliyi `KADIR_LEAK_CHECK=1` ile çalıştırabilirsiniz.
