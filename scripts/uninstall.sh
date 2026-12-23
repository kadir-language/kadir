#!/usr/bin/env bash
set -euo pipefail

PREFIX="${KADIR_PREFIX:-$HOME/.local}"
BIN_DIR="${KADIR_BIN_DIR:-$PREFIX/bin}"
SHARE_DIR="$PREFIX/share/kadir"

if [ -L "$BIN_DIR/kadir" ] || [ -f "$BIN_DIR/kadir" ]; then
    rm -f "$BIN_DIR/kadir"
    echo "Kaldırıldı: $BIN_DIR/kadir"
fi

if [ -d "$SHARE_DIR" ]; then
    rm -rf "$SHARE_DIR"
    echo "Kaldırıldı: $SHARE_DIR"
fi

echo "KADİR 0.1.0 kaldırıldı."
