#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"

echo "Building almost (release)..."
cd "$ROOT"
cargo build --release

echo "Installing binary, desktop entry, and icon into $PREFIX..."
install -Dm755 "$ROOT/target/release/almost" "$PREFIX/bin/almost"
install -Dm644 "$ROOT/share/almost.desktop" "$PREFIX/share/applications/almost.desktop"
install -Dm644 "$ROOT/share/almost.svg" "$PREFIX/share/icons/hicolor/scalable/apps/almost.svg"

if command -v update-desktop-database >/dev/null 2>&1; then
  update-desktop-database "$PREFIX/share/applications" 2>/dev/null || true
fi

echo "Installed: $("$PREFIX/bin/almost" --version)"
echo "Launch 'Almost' from the Omarchy app launcher (Super + Space) or run 'almost'."
