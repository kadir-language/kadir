---
title: "Turkish Morphology"
description: "How KADIR resolves suffixes, vowel harmony, and Unicode."
---

`kadir-morphology` runs after parsing and resolves:

- **Case & possessive suffixes:** `sayıyı`, `listenin`, `kişinin yaşı`, `adresinin ilçesi`.
- **Apostrophes on numbers & identifiers:** `18'den`, `kadir'in`.
- **Strict vowel harmony:** Enforces `mı/mi/mu/mü` on question clauses.
- **Unicode NFC & Grapheme Clusters:** String lengths count visible grapheme clusters via `unicode-segmentation`.
