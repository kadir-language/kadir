---
title: "Memory Model (RC + COW)"
description: "Reference counting, copy-on-write, and leak checking."
---

Values (strings, lists, dicts, records, `durum` enum ADTs, and `KadirKapama` closures) use deterministic RC + COW semantics. Parameterless enum variants allocate zero payload arrays, and closures capture heap values by value (single retain, read-only inside the closure, no recursive closures) to preserve a cycle-free DAG object graph. Compile and run any binary with `KADIR_LEAK_CHECK=1` to assert zero live heap objects at exit.
