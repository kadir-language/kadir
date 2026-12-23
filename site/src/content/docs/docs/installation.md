---
title: "Installation"
description: "Install KADIR 0.1.0 on Linux x86-64 or build from source."
---

## Prebuilt Release (Linux x86-64)

Download the official `0.1.0` archive from [GitHub Releases](https://github.com/kadir-language/kadir/releases/tag/v0.1.0):

```bash
curl -LO https://github.com/kadir-language/kadir/releases/download/v0.1.0/kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
curl -LO https://github.com/kadir-language/kadir/releases/download/v0.1.0/kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256

sha256sum -c kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
cd kadir-0.1.0-x86_64-unknown-linux-gnu
./install.sh
```

`install.sh` installs `kadir` and `libkadir_runtime.a` into `~/.local/share/kadir/bin` and symlinks `~/.local/bin/kadir`.

```bash
export PATH="$HOME/.local/bin:$PATH"
kadir --version
```

To uninstall, run `~/.local/share/kadir/uninstall.sh`.

## Build from Source

Requires Rust `1.100.1` (`edition = "2024"`) and a C linker (`cc`):

```bash
git clone https://github.com/kadir-language/kadir.git
cd kadir
cargo build --workspace --release --locked
./target/release/kadir --version
```
