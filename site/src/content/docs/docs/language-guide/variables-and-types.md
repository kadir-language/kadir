---
title: "Variables & Types"
description: "Variable declarations, updates, and primitive types."
---

Mutable variables are declared with `değişken` (or bare `olsun.` for backward compatibility) and updated with `artık ... olsun.`. Immutable bindings are declared with `sabit` and cannot be reassigned or mutated:

```kadir title="degiskenler.ak"
sabit pi 3.14159 olsun.
değişken yaş 25 olsun.
isim "Kadir" olsun.
oran 3.5 olsun.
aktif doğru olsun.

artık yaş 26 olsun.
yaş artık 27 olsun.
"Merhaba {isim}, yaşın {yaş}." de.
```

- **Division:** `/` always produces a float (`30 / 20` $\to$ `1,5` on display), `//` performs floor integer division, and `%` computes remainder.
- **Display vs. Data:** Floats display with a Turkish comma (`3,5`) on stdout, while source code and file/JSON serialization use `.` (`3.5`).
