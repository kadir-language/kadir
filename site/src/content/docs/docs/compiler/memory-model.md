---
title: "Memory Model (RC + COW)"
description: "Reference counting, copy-on-write, and leak checking."
---

Values (strings, lists, dicts, records, and `durum` enum ADTs) use deterministic RC + COW semantics. Parameterless enum variants allocate zero payload arrays. Compile and run any binary with `KADIR_LEAK_CHECK=1` to assert zero live heap objects at exit.
