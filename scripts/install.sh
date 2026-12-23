#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PREFIX="${KADIR_PREFIX:-$HOME/.local}"
BIN_DIR="${KADIR_BIN_DIR:-$PREFIX/bin}"
SHARE_DIR="$PREFIX/share/kadir"

mkdir -p "$SHARE_DIR/bin" "$BIN_DIR"
cp "$SCRIPT_DIR/bin/kadir" "$SHARE_DIR/bin/kadir"
cp "$SCRIPT_DIR/bin/libkadir_runtime.a" "$SHARE_DIR/bin/libkadir_runtime.a"
chmod +x "$SHARE_DIR/bin/kadir"

for doc in LICENSE THIRD_PARTY_NOTICES.md CHANGELOG.md RELEASE-NOTES-0.1.0.md README.md uninstall.sh; do
    if [ -f "$SCRIPT_DIR/$doc" ]; then
        cp "$SCRIPT_DIR/$doc" "$SHARE_DIR/$doc"
    fi
done
if [ -f "$SHARE_DIR/uninstall.sh" ]; then
    chmod +x "$SHARE_DIR/uninstall.sh"
fi

ln -sfn "$SHARE_DIR/bin/kadir" "$BIN_DIR/kadir"

echo "KADİR 0.1.0 kuruldu: $BIN_DIR/kadir -> $SHARE_DIR/bin/kadir"
case ":$PATH:" in
    *":$BIN_DIR:"*) ;;
    *) echo "Not: '$BIN_DIR' PATH ortam değişkeninizde değil. Kabuk ayarınıza ekleyin." ;;
esac
