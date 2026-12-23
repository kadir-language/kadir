---
title: "Güvenlik Modeli"
description: "Ed25519 imzalı indeksler, USTAR doğrulaması ve SHA-256 önbellek."
---

- Yalnızca `.tar.gz` POSIX USTAR arşivleri kabul edilir (sembolik bağlantı ve yol aşımı reddedilir).
- `kadir-tree-v1` kanonik SHA-256 ağaç özeti derleme öncesi önbelleği doğrular.
- `kadir derle` hiçbir koşulda kendiliğinden internete çıkmaz.
