#!/usr/bin/env bash
# Builds TwentyRecap.dmg for Apple silicon. Needs: Xcode, pnpm, uv (brew install uv) and `pnpm install` done.
#
# With the maintainer's keys (see signing.sh) the app is signed with the Developer ID and notarized by Apple, and
# TwentyRecap.app.tar.gz and its .sig are made, which the app updates itself with. Without them it is signed ad-hoc: it
# runs, but macOS stops the first launch until the person allows it.
# To notarize with a Developer ID of your own, which is in your keychain:
#   APPLE_SIGNING_IDENTITY="Developer ID Application: <name> (<team>)"
#   APPLE_API_KEY=<key id>  APPLE_API_ISSUER=<issuer id>  APPLE_API_KEY_PATH=<AuthKey_….p8>
# APPLE_SIGNING_IDENTITY=- signs ad-hoc in any case.
set -euo pipefail

cd "$(dirname "$0")/.."

fail() { echo "error: $*" >&2; exit 1; }

[[ $(uname -sm) == "Darwin arm64" ]] || fail "build on an Apple silicon Mac"
command -v uv >/dev/null || fail "uv is missing: brew install uv"

. scripts/signing.sh
# The identity in tauri.conf.json is never used: it is for development, and its certificate holds a personal email.
identity=${APPLE_SIGNING_IDENTITY:-}
p12=
if [[ -z $identity ]]; then
  [[ -e $developer_id ]] && p12=$developer_id || identity=-
fi
case $identity in
  -) notarize= ;;
  "" | "Developer ID Application: "*)
    notarize=1
    notary_defaults
    : "${APPLE_API_KEY:?needed to notarize}" "${APPLE_API_ISSUER:?needed to notarize}" "${APPLE_API_KEY_PATH:?needed to notarize}"
    notary=(--key "$APPLE_API_KEY_PATH" --key-id "$APPLE_API_KEY" --issuer "$APPLE_API_ISSUER")
    ;;
  *) fail "APPLE_SIGNING_IDENTITY must be '-' or a 'Developer ID Application: …' identity" ;;
esac
# Tauri signs ad-hoc; the Developer ID is put on below, so that no other program of the build ever sees the keys.
export APPLE_SIGNING_IDENTITY=-
unset APPLE_CERTIFICATE APPLE_CERTIFICATE_PASSWORD APPLE_ID APPLE_PASSWORD APPLE_TEAM_ID
unset APPLE_API_KEY APPLE_API_ISSUER APPLE_API_KEY_PATH

export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/src-tauri/target}"
[[ $CARGO_TARGET_DIR == /* ]] || CARGO_TARGET_DIR=$PWD/$CARGO_TARGET_DIR
. scripts/remap-paths.sh
remap_paths

name="Twenty Recap"
app="$CARGO_TARGET_DIR/release/bundle/macos/$name.app"
dmg="$CARGO_TARGET_DIR/release/bundle/dmg/TwentyRecap.dmg"
update="$CARGO_TARGET_DIR/release/bundle/macos/TwentyRecap.app.tar.gz"

pnpm models
rm -rf "$app" "$dmg" "$dmg.build" "$update" "$update.sig" "$update.build"
from=$(source_state)
pnpm tauri build --bundles app

# --- what is inside ---
for file in MacOS/twenty-recap Resources/resources/models/{vi.tzf,en-es-it-pt.tzf,silero_vad.onnx} \
  Resources/resources/licenses/THIRD_PARTY.txt Resources/vi.lproj/InfoPlist.strings; do
  [[ -s "$app/Contents/$file" ]] || fail "the app lacks Contents/$file"
done
if grep -rqaF -e "$HOME" -e "$PWD" -e "$CARGO_TARGET_DIR" "$app"; then
  fail "the app holds paths of this machine"
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/twenty-recap-dmg.XXXXXX")
mount=
cleanup() {
  [[ -z $mount ]] || hdiutil detach "$mount" -force -quiet || true
  [[ ! -e $work/build.keychain-db ]] || security delete-keychain "$work/build.keychain-db" || true
  rm -rf "$work"
}
trap cleanup EXIT

# --- the Developer ID ---
sign=(codesign --force --timestamp)
# Fails unless Apple accepts the file, and says why not.
submit() {
  local answer id
  answer=$(xcrun notarytool submit "$1" --wait --output-format json "${notary[@]}")
  if [[ $(plutil -extract status raw - <<<"$answer") != Accepted ]]; then
    id=$(plutil -extract id raw - <<<"$answer")
    xcrun notarytool log "$id" "${notary[@]}" >&2 || true
    fail "Apple did not accept $1"
  fi
}
if [[ $p12 ]]; then
  # In a keychain of its own, which is gone after the build and which no dialog ever asks about.
  keychain=$work/build.keychain-db
  password=$(openssl rand -hex 32)
  p12_password=$(secret "Twenty Recap Developer ID key")
  # Through standard input: arguments can be seen by every program. What it prints holds nothing of use.
  security -i >/dev/null <<EOF
create-keychain -p $password "$keychain"
unlock-keychain -p $password "$keychain"
set-keychain-settings "$keychain"
import "$p12" -k "$keychain" -P "$p12_password" -T /usr/bin/codesign
set-key-partition-list -S apple-tool:,apple: -s -k $password "$keychain"
EOF
  unset password p12_password
  identity=$(security find-identity -p codesigning "$keychain" | sed -n 's/^ *1) \([0-9A-F]\{40\}\) "Developer ID Application: .*/\1/p' | sort -u)
  [[ $identity ]] || fail "$p12 holds no Developer ID certificate"
  sign+=(--keychain "$keychain")
fi
if [[ $notarize ]]; then
  sign+=(--sign "$identity")
  "${sign[@]}" --options runtime --entitlements src-tauri/Entitlements.plist "$app"
  ditto -c -k --keepParent "$app" "$work/app.zip"
  submit "$work/app.zip"
  xcrun stapler staple "$app"
fi

# --- who signed it ---
# Fails when a signature names a development certificate or holds an email address.
check_signature() {
  local text
  codesign --verify --deep --strict "$1"
  text=$(codesign -dvvv -r- "$1" 2>&1)
  rm -f "$work"/cert*
  codesign -d --extract-certificates="$work/cert" "$1" 2>/dev/null
  for cert in "$work"/cert*; do
    [[ ! -e $cert ]] || text+=$'\n'$(openssl x509 -inform DER -in "$cert" -noout -text 2>&1)
  done
  if grep -qE 'Apple Development|[[:alnum:]._%+-]+@[[:alnum:].-]+\.[[:alpha:]]{2,}' <<<"$text"; then
    fail "$1 is signed with a personal certificate"
  fi
  if [[ $notarize ]]; then
    grep -q '^Authority=Developer ID Application: ' <<<"$text" || fail "$1 is not signed with the Developer ID"
  else
    grep -q '^Signature=adhoc' <<<"$text" || fail "$1 is not signed ad-hoc"
  fi
}
check_signature "$app"
[[ ! $notarize ]] || xcrun stapler validate "$app"

# --- the update ---
if [[ -e $update_key ]]; then
  # No extended attributes and no account name of this machine in the archive.
  COPYFILE_DISABLE=1 tar --no-xattrs --no-mac-metadata --uid 0 --gid 0 --uname "" --gname "" \
    -czf "$update" -C "$(dirname "$app")" "$name.app"
  mkdir "$work/update"
  tar -xzf "$update" -C "$work/update"
  check_signature "$work/update/$name.app"
  sign_update "$update" "$(app_version)"
fi

# --- the disk image ---
swift scripts/dmg/background.swift src/assets/fonts "$work/background.png" 1 ${notarize:---unnotarized}
swift scripts/dmg/background.swift src/assets/fonts "$work/background@2x.png" 2 ${notarize:---unnotarized}

# A volume of the same name would push this one to "Twenty Recap 1", and the background would not be found.
[[ ! -e "/Volumes/$name" ]] || fail "eject the '$name' disk first"
mkdir -p "$work/root/.background"
tiffutil -cathidpicheck "$work/background.png" "$work/background@2x.png" -out "$work/root/.background/background.tiff" >/dev/null
ditto "$app" "$work/root/$name.app"
ln -s /Applications "$work/root/Applications"
cp src-tauri/icons/icon.icns "$work/root/.VolumeIcon.icns"

hdiutil create -quiet -volname "$name" -srcfolder "$work/root" -fs HFS+ -format UDRW -size 200m "$work/writable.dmg"
hdiutil attach "$work/writable.dmg" -nobrowse -noautoopen -quiet
mount="/Volumes/$name"
uv run --quiet --no-project scripts/dmg/layout.py "$mount" "$name.app"
xcrun SetFile -a C "$mount" # show the volume icon
rm -rf "$mount/.fseventsd"
sync
hdiutil detach "$mount" -quiet
mount=

mkdir -p "$(dirname "$dmg")"
hdiutil convert -quiet "$work/writable.dmg" -format UDZO -imagekey zlib-level=9 -o "$dmg"

if [[ $notarize ]]; then
  "${sign[@]}" "$dmg"
  submit "$dmg"
  xcrun stapler staple "$dmg"
  check_signature "$dmg"
  spctl -a -t open --context context:primary-signature -vv "$dmg"
fi
hdiutil verify -quiet "$dmg"
record_build "$from" "$app/Contents/MacOS/twenty-recap" "$dmg"
[[ ! -e $update ]] || record_build "$from" "$app/Contents/MacOS/twenty-recap" "$update"

echo
[[ $notarize ]] && echo "Signed and notarized." || echo "Signed ad-hoc, not notarized: macOS asks the person to allow the first launch."
[[ -e $update_key ]] && ls -lh "$update" "$update.sig" || echo "No update made: $update_key is missing."
ls -lh "$dmg"
shasum -a 256 "$dmg"
