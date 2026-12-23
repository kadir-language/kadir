---
title: "Variables & Types"
description: "Variable declarations, updates, and primitive types."
---

Variables are declared with `olsun.` and updated with `artık ... olsun.`.

```kadir title="degiskenler.ak"
isim "Kadir" olsun.
yaş 25 olsun.
oran 3.5 olsun.
aktif doğru olsun.

yaş artık 26 olsun.
"Merhaba {isim}, yaşın {yaş}." de.
```

- **Division:** `/` always produces a float (`30 / 20` $\to$ `1,5` on display), `//` performs floor integer division, and `%` computes remainder.
- **Display vs. Data:** Floats display with a Turkish comma (`3,5`) on stdout, while source code and file/JSON serialization use `.` (`3.5`).
