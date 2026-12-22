#!/usr/bin/env bash
set -euo pipefail

if ! command -v godot4 >/dev/null 2>&1 && ! command -v godot >/dev/null 2>&1; then
  echo "Godot 4 kurulu değil. Canlı doğrulama için Godot 4.2+ kurup şu komutu çalıştırın:"
  echo "  godot4 --headless --path examples/godot_test --quit"
  exit 0
fi

GODOT_BIN=$(command -v godot4 || command -v godot)
cargo build --release -p kadir-runtime
mkdir -p examples/godot_test/bin
cp target/release/libkadir_runtime.so examples/godot_test/bin/ 2>/dev/null || true
"$GODOT_BIN" --headless --path examples/godot_test --quit
