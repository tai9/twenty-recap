#!/usr/bin/env bash
# Builds the Windows installer on macOS. Needs: brew install llvm makensis, cargo-xwin, and
# rustup target add x86_64-pc-windows-msvc. The Microsoft SDK (about 600 MB) is downloaded on the first run.
set -euo pipefail

cd "$(dirname "$0")/.."
export PATH="$(brew --prefix llvm)/bin:$PATH"
export XWIN_ARCH=x86_64

pnpm models
pnpm tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis
ls -lh src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/*.exe
