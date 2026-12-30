#!/usr/bin/env bash
# Builds the Windows installer on macOS. Needs: brew install llvm makensis, cargo-xwin, and
# rustup target add x86_64-pc-windows-msvc. The Microsoft SDK (about 600 MB) is downloaded on the first run.
# With the maintainer's update key (see signing.sh) it also makes the .sig that the app updates itself with.
set -euo pipefail

cd "$(dirname "$0")/.."
export PATH="$(brew --prefix llvm)/bin:$PATH"
export XWIN_ARCH=x86_64
export LANG="${LANG:-en_US.UTF-8}" # without one makensis stops with std::bad_alloc
. scripts/signing.sh
. scripts/remap-paths.sh
remap_paths

version=$(app_version)
release="${CARGO_TARGET_DIR:-src-tauri/target}/x86_64-pc-windows-msvc/release"
setup="$release/bundle/nsis/Twenty Recap_${version}_x64-setup.exe"
rm -f "$setup" "$setup.sig" "$setup.build"
from=$(source_state)

pnpm models
pnpm tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis
record_build "$from" "$release/twenty-recap.exe" "$setup"
ls -lh "$setup"
if [[ -e $update_key ]]; then
  sign_update "$setup" "$version"
  ls -lh "$setup.sig"
else
  echo "No update made: $update_key is missing."
fi
