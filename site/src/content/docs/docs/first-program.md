---
title: "First Program"
description: "Write, compile, and run your first KADIR program."
---

Create `merhaba.ak`:

```kadir title="merhaba.ak"
"Merhaba dünya!" de.
```

Compile to a native Linux x86-64 ELF executable and run it:

```bash
kadir derle merhaba.ak -o merhaba
./merhaba
```

Or compile and run directly:

```bash
kadir çalıştır merhaba.ak
```
