#!/usr/bin/env bash
# Baut das Spiel als WebAssembly nach web/pkg (für Browser und Tauri).
# Voraussetzung: Rust (rustup). Fehlendes wird automatisch installiert.
set -euo pipefail
cd "$(dirname "$0")/../game"

PROFILE="${1:-release}"
rustup target add wasm32-unknown-unknown >/dev/null

# wasm-bindgen-cli muss exakt zur Version in Cargo.lock passen
WBG=$(awk '/name = "wasm-bindgen"$/{getline; gsub(/version = |"/,""); print; exit}' Cargo.lock)
if ! command -v wasm-bindgen >/dev/null || ! wasm-bindgen --version | grep -q "$WBG"; then
  echo "Installiere wasm-bindgen-cli $WBG …"
  cargo install wasm-bindgen-cli --version "$WBG" --locked
fi

if [ "$PROFILE" = "dev" ]; then
  cargo build --lib --target wasm32-unknown-unknown
  WASM=target/wasm32-unknown-unknown/debug/wkick.wasm
else
  cargo build --lib --release --target wasm32-unknown-unknown
  WASM=target/wasm32-unknown-unknown/release/wkick.wasm
fi

wasm-bindgen --target web --no-typescript --out-dir ../web/pkg "$WASM"

# optional: kleiner machen (binaryen)
if command -v wasm-opt >/dev/null && [ "$PROFILE" != "dev" ]; then
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int -o ../web/pkg/wkick_bg.wasm ../web/pkg/wkick_bg.wasm
fi
echo "Fertig: web/pkg/ ($(du -h ../web/pkg/wkick_bg.wasm | cut -f1))"
