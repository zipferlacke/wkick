#!/usr/bin/env bash
# Desktop-App mit Tauri 2 bauen (Windows/macOS/Linux).
# Linux braucht: libwebkit2gtk-4.1-dev, libgtk-3-dev, librsvg2-dev (siehe tauri.app)
set -euo pipefail
cd "$(dirname "$0")/.."
./scripts/build-web.sh
command -v cargo-tauri >/dev/null || cargo install tauri-cli --version "^2" --locked
cd src-tauri
cargo tauri build
