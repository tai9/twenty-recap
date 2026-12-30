#!/usr/bin/env bash
# Downloads the speech models bundled with the app and checks their hashes.
set -euo pipefail

REV=ded454fb883c967cbb970a866170ada4b7f85fc9
BASE="https://raw.githubusercontent.com/dkaraush/tinyasr/$REV/models"
OUT="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/resources/models"
mkdir -p "$OUT"

fetch() {
  local name=$1 sha=$2
  if [[ -f "$OUT/$name" ]]; then return; fi
  echo "Downloading $name"
  curl -fsSL "$BASE/$name.gz" -o "$OUT/$name.gz"
  echo "$sha  $OUT/$name.gz" | shasum -a 256 -c - >/dev/null
  gunzip -f "$OUT/$name.gz"
}

fetch vi.tzf 3181dd5e2382c447fb09e204b90dd43f5cf93d44dab32ee20bb2b162cee139bb
fetch en-es-it-pt.tzf 7f2dcfcf16abd076769291aff538afa48ae08697c1ec69b90c7b9896f28b2e20
fetch silero_vad.onnx 4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13
