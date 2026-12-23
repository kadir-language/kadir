---
title: "Security Model"
description: "Ed25519 signed indexes, USTAR verification, and SHA-256 cache."
---

- Only `.tar.gz` POSIX USTAR archives are accepted (symlinks and path traversal rejected).
- `kadir-tree-v1` canonical SHA-256 tree hashing verifies cached packages before compilation.
- `kadir derle` never accesses the internet automatically.
