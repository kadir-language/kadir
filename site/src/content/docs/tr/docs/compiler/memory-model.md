---
title: "Bellek Modeli (RC + COW)"
description: "Referans sayımı, yazma anında kopyalama ve sızıntı denetimi."
---

Değerler (metin, liste, sözlük, kayıt, `durum` enum ADT'leri ve `KadirKapama` kapamaları) deterministik RC + COW semantiği kullanır. Parametresiz enum seçenekleri ek veri dizisi ayırmaz; kapamalar heap değerlerini değerle yakalar (tek retain, içeride salt okunur, özyinelemesiz) ve nesne grafını döngüsüz DAG olarak korur. Çıkışta sıfır canlı nesne doğrulaması için ikiliyi `KADIR_LEAK_CHECK=1` ile çalıştırabilirsiniz.
