---
title: "What is KADIR?"
description: "Overview of the KADIR Programming Language."
---

KADIR is a statically typed, natively compiled, general-purpose programming language designed so developers can write deterministic Turkish sentences instead of traditional English-keyword syntax.

## Core Principles

- **Unambiguous Turkish grammar:** Every sentence pattern maps to a single deterministic AST node. No AI or LLM is used at compile time or runtime.
- **Post-parse morphology:** `kadir-morphology` resolves Turkish suffixes, vowel harmony, and possessive endings after parsing.
- **Native machine code:** `.ak` source files lower through KADIR IR and Cranelift `0.139.0` into standalone Linux x86-64 ELF binaries.
- **RC + COW memory model:** Values use deterministic reference counting with copy-on-write isolation.

See the [Language Guide](/docs/language-guide/variables-and-types/) or jump straight to [Installation](/docs/installation/).
