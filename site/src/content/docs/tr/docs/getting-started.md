---
title: "KADİR Nedir?"
description: "KADİR Programlama Diline genel bakış."
---

KADİR, geleneksel İngilizce anahtar sözcükler yerine deterministik Türkçe cümle kalıplarıyla yazılım geliştirmenizi sağlayan, statik tipli ve yerel makine koduna derlenen genel amaçlı bir programlama dilidir.

## Temel İlkeler

- **Belirsizliksiz Türkçe gramer:** Her cümle kalıbı tek bir kesin AST düğümüne karşılık gelir. Derleme veya çalışma sırasında yapay zekâ kullanılmaz.
- **Ayrıştırma sonrası morfoloji:** `kadir-morphology`, ekleri, ünlü uyumunu ve iyelik eklerini ayrıştırmadan sonra çözer.
- **Gerçek makine kodu:** `.ak` dosyaları KADİR IR ve Cranelift `0.139.0` üzerinden Linux x86-64 ELF ikililerine derlenir.
- **RC + COW bellek modeli:** Değerler referans sayımı ve yazma anında kopyalama yalıtımıyla yönetilir.

[Kurulum](/tr/docs/installation/) veya [Dil Rehberi](/tr/docs/language-guide/variables-and-types/) sayfasıyla devam edebilirsiniz.
