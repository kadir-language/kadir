---
title: "Memory Model (RC + COW)"
description: "Reference counting, copy-on-write, and leak checking."
---

Values use deterministic RC + COW semantics. Compile and run any binary with `KADIR_LEAK_CHECK=1` to assert zero live heap objects at exit.
