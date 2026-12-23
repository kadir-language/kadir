---
title: "Kurulum"
description: "Linux x86-64 üzerinde KADİR 0.1.0 kurulumu ve kaynak koddan derleme."
---

## Hazır Dağıtım Paketi (Linux x86-64)

Resmî `0.1.0` arşivini [GitHub Releases](https://github.com/kadir-language/kadir/releases/tag/v0.1.0) sayfasından indirin:

```bash
curl -LO https://github.com/kadir-language/kadir/releases/download/v0.1.0/kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
curl -LO https://github.com/kadir-language/kadir/releases/download/v0.1.0/kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256

sha256sum -c kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf kadir-0.1.0-x86_64-unknown-linux-gnu.tar.gz
cd kadir-0.1.0-x86_64-unknown-linux-gnu
./install.sh
```

`install.sh`, `kadir` ve `libkadir_runtime.a` dosyalarını `~/.local/share/kadir/bin` altına kurar ve `~/.local/bin/kadir` bağlantısını oluşturur.

```bash
export PATH="$HOME/.local/bin:$PATH"
kadir --version
```

Kaldırmak için `~/.local/share/kadir/uninstall.sh` çalıştırın.

## Kaynak Koddan Derleme

Rust `1.100.1` (`edition = "2024"`) ve bir C bağlayıcısı (`cc`) gerektirir:

```bash
git clone https://github.com/kadir-language/kadir.git
cd kadir
cargo build --workspace --release --locked
./target/release/kadir --version
```
