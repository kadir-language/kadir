<div align="center">

```text
 _  __   _    ____ ___ ____
| |/ /  / \  |  _ \_ _|  _ \
| ' /  / _ \ | | | | || |_) |
| . \ / ___ \| |_| | ||  _ <
|_|\_\_/   \_\____/___|_| \_\
```

# KADIR Programming Language

**Programming as natural as thinking in your own language.**

A general-purpose, statically typed, natively compiled programming language with deterministic Turkish natural-language syntax, a custom IR, and a Cranelift backend.

[![Release](https://img.shields.io/badge/release-v0.1.0-blue.svg)](https://github.com/kadir-language/kadir/releases/tag/v0.1.0)
[![License](https://img.shields.io/badge/license-MIT%20%2F%20Apache--2.0-green.svg)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Linux%20x86--64-lightgrey.svg)](#platform-support)

**English** | [Türkçe](README.tr.md)

[Installation](#installation) • [Quick Start](#run-your-first-program) • [Examples](#project-examples) • [Documentation](#documentation)

</div>

---

## What is KADIR?

KADIR lets you write software the way you explain a task to another person in Turkish—without giving up determinism, static type safety, or native machine-code performance.

- **Natural Turkish syntax:** Programs are written as clear Turkish sentences using a closed, unambiguous grammar. No AI or LLM is used at compile time or runtime.
- **Morphological analysis engine:** A dedicated Turkish morphology layer resolves suffixes, vowel harmony, possessive endings, and case markers after parsing.
- **True native compilation:** Source files (`.ak`) are lowered through KADIR IR and compiled to native executables via Cranelift (`0.139.0`) and a Rust-backed C ABI runtime.
- **Custom IR and runtime:** Memory safety is handled deterministically through reference counting with copy-on-write (RC + COW) value semantics.
- **General-purpose design:** Built to grow from simple scripts into modular applications with records, networking, databases, GUIs, and 2D games.

---

## How KADIR Looks

All examples below are verified directly with the `kadir` 0.1.0 compiler.

### Variables and String Interpolation

Values are bound with `olsun.` and printed with `de.`—curly braces interpolate variables directly inside strings.

```text
isim "Kadir" olsun.
yaş 25 olsun.

"Merhaba {isim}, yaşın {yaş}." de.
```

### Conditionals

Boolean questions enforce Turkish vowel harmony (`mı / mi / mu / mü`) and open blocks with `öyleyse:` / `değilse:`, closed by `tamamdır.`.

```text
yaş 20 olsun.

yaş 18'den büyük mü? öyleyse:
    "Girebilirsin!" de.
değilse:
    "Giremezsin!" de.
tamamdır.
```

### Loops

Fixed-count loops (`kere şunu yap:`) and conditional loops (`olduğu sürece şunu yap:`) support `döngüden çık.` and `sonrakine geç.`.

```text
5 kere şunu yap:
    "Merhaba dünya!" de.
tamamdır.
```

### Functions

Functions (`iş`) declare named parameters, compute results deterministically, and support recursion and monomorphization.

```text
topla diye bir iş oluştur:
    birinci ve ikinci sayıları al.
    birinci + ikinci sonucunu geri ver.
tamamdır.

topla işini 10 ve 20 ile yap, sonucu toplam olarak aklında tut.
toplam de.
```

---

## Why KADIR?

### Turkish Syntax & Morphology Engine
Every sentence pattern maps to a single deterministic AST node. After parsing, `kadir-morphology` resolves Turkish suffixes (such as `sayıyı`, `listenin`, `kişinin yaşı`) with strict vowel harmony and Unicode NFC normalization.

### Native Compiler
`kadir` compiles `.ak` source files through `kadir-ir` and Cranelift into standalone Linux x86-64 ELF binaries linked against `libkadir_runtime.a`—requiring no Python or VM at runtime.

### Variables, Data Types, Lists & Dictionaries
Supports integers, floats (with Turkish comma formatting on display), booleans, Unicode grapheme-aware strings, lists, and insertion-ordered dictionaries—all backed by RC + COW value semantics.

### Functions, Recursion & User-Defined Types
Supports named functions (`iş`), recursive calls with depth protection, user-defined records (`tür tanımla` / `oluştur`) with nested fields, and multi-file modules (`kütüphanesini kullan.` / `dışarıya aç.`).

### Files, JSON, HTTP, WebSocket & SQLite
Built-in standard capabilities for atomic file I/O, JSON parsing/serialization, HTTPS requests (`reqwest`), HTTP servers (`axum`), WebSockets, and SQLite via `sqlx` (`0.9.1` with bundled SQLite `3.54.1`). User values in SQL queries should always use `?` placeholders with `parametreleriyle`.

### Desktop GUI & 2D Game Runtime *(Linux verified; extra backends experimental)*
Includes an `eframe`/`egui`-backed desktop windowing layer and a 2D game loop with keyboard/mouse input, collision checks, and audio. Live `raylib` compilation and Godot 4 GDExtension verification remain experimental.

### Local Package Manager *(Offline & local TLS verified; central registry not live yet)*
Provides `kadir.toml`, `kadir.lock`, deterministic SemVer 2.0 resolution, `.tar.gz` archive verification, SHA-256 tree hashing, and Ed25519-signed index support. A public central production package registry is not yet hosted.

---

## Installation

### Prebuilt Binary (Linux x86-64)

Download the official `0.1.0` release from [GitHub Releases](https://github.com/kadir-language/kadir/releases/tag/v0.1.0):

```bash
curl -LO https://github.com/kadir-language/kadir/releases/download/v0.1.0/kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
curl -LO https://github.com/kadir-language/kadir/releases/download/v0.1.0/kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256

sha256sum -c kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
cd kadir-0.1.0-x86_64-unknown-linux-gnu
./install.sh
```

`install.sh` places `kadir` and `libkadir_runtime.a` under `~/.local/share/kadir/bin` and symlinks `~/.local/bin/kadir`. Ensure `~/.local/bin` is in your `PATH`:

```bash
export PATH="$HOME/.local/bin:$PATH"
kadir --version
```

### Build from Source

Requires Rust `1.100.1` (edition `2024`) and a C linker (`cc` / `gcc`):

```bash
git clone https://github.com/kadir-language/kadir.git
cd kadir
cargo build --workspace --release --locked
./target/release/kadir --version
```

---

## Run Your First Program

1. Create a file named `merhaba.ak`:

```text
"Merhaba dünya!" de.
```

2. Compile it to a native executable and run it:

```bash
kadir derle merhaba.ak -o merhaba
./merhaba
```

Or compile and run in one step:

```bash
kadir çalıştır merhaba.ak
```

---

## Project Examples

Explore working programs in [`examples/`](examples):

- [First Program](examples/merhaba.ak) — Minimal native output in a single Turkish sentence.
- [Loops](examples/donguler.ak) — Fixed-count loops, conditional loops, `döngüden çık.`, and `sonrakine geç.`.
- [Lists](examples/listeler.ak) — List operations, sorting, iteration, and copy-on-write isolation.
- [Functions](examples/isler.ak) — Function definitions, numeric polymorphism, and recursion.
- [Records](examples/kayitlar.ak) — User-defined record types with nested fields and possessive suffixes.
- [File I/O](examples/dosyalar.ak) — Reading, writing, and checking files without manual handle management.
- [SQLite Database](examples/veritabani.ak) — Parameterized queries, inserts, and table creation.
- [Multi-File Modules](examples/modul_proje/ana.ak) — Importing exported functions and records across `.ak` files.
- [2D Game](examples/oyun_ilk.ak) — Playable 2D loop with player movement, collisions, and score.

---

## Platform Support

| Target | Status | Notes |
|---|---|---|
| **Linux x86-64** | **Officially Verified** | Native ELF compilation, runtime execution, and leak-checked `0.1.0` release. |
| **Windows** | Experimental | COFF object emission and project templates; not yet verified on live Windows hosts. |
| **macOS** | Experimental | Mach-O object emission; not yet verified on live macOS hosts. |
| **Android / iOS** | Experimental | ARM64 object emission and project templates; device packaging unverified. |
| **WebAssembly** | Experimental | `wasm-encoder` output supported for core constructs; records not yet verified. |

---

## Documentation

### Language & Grammar
- [Language Guide](docs/LANGUAGE-GUIDE.md) — Complete tour of KADIR syntax and standard capabilities.
- [Grammar Specification](docs/GRAMMAR.md) — Sentence patterns, block rules, and reserved words.
- [Turkish Morphology](docs/TURKISH-MORPHOLOGY.md) — Suffix resolution, vowel harmony, and case rules.
- [Vision](docs/VISION.md) — Design philosophy and guiding principles.

### Compiler, Types & Runtime
- [Type System](docs/TYPE-SYSTEM.md) — Static typing, inference, and scoping rules.
- [Compiler Architecture](docs/COMPILER-ARCHITECTURE.md) — Pipeline from `.ak` source to IR and Cranelift.
- [Runtime & C ABI](docs/RUNTIME.md) — Rust runtime library and C ABI boundary.
- [Memory Model](docs/MEMORY-MODEL.md) — Reference counting and copy-on-write value semantics.

### Targets & Roadmap
- [Platform Targets](docs/PLATFORM-TARGETS.md) — Detailed cross-compilation and SDK status.
- [Roadmap](docs/ROADMAP.md) — Completed stages and future milestones.
- [Design Decisions](docs/DECISIONS.md) — Engineering decision log.

---

## Contributing and License

Contributions, bug reports, and feedback are welcome via [GitHub Issues](https://github.com/kadir-language/kadir/issues) on [kadir-language/kadir](https://github.com/kadir-language/kadir).

KADIR is dual-licensed under **MIT OR Apache-2.0**. See [LICENSE](LICENSE), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), and [CHANGELOG.md](CHANGELOG.md) for details.
