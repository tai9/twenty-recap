# Sourced by the release builds: the maintainer's keys. They live outside the repository, in ~/.tauri; their passwords
# are in the login keychain. Without them the builds still work, but make no update and sign the Mac app ad-hoc.
#
# twenty-recap.key                 signs the updates; the app holds the public half and refuses anything else. It cannot
#                                  be replaced: without it no installed app accepts an update any more
# twenty-recap-developer-id.p12    the Developer ID certificate: macOS opens the app without a warning, and keeps the
#                                  microphone and screen permissions from one version to the next
KEYS=${TWENTY_RECAP_KEYS:-$HOME/.tauri}
update_key=$KEYS/twenty-recap.key
developer_id=$KEYS/twenty-recap-developer-id.p12

# What notarizing needs, for the maintainer; variables that are set already win.
notary_defaults() {
  local folder=$HOME/.appstoreconnect
  [[ -e $folder/fastlane_api_key.json ]] || return 0
  export APPLE_API_KEY=${APPLE_API_KEY:-$(plutil -extract key_id raw "$folder/fastlane_api_key.json")}
  export APPLE_API_ISSUER=${APPLE_API_ISSUER:-$(plutil -extract issuer_id raw "$folder/fastlane_api_key.json")}
  export APPLE_API_KEY_PATH=${APPLE_API_KEY_PATH:-$folder/private_keys/AuthKey_$APPLE_API_KEY.p8}
}

# Prints a password. Only for use inside $(…).
secret() {
  security find-generic-password -a twenty-recap -s "$1" -w ||
    { echo "error: the login keychain has no '$1'" >&2; return 1; }
}

# sign_update <file> <version>: writes <file>.sig. The version is part of the signature.
sign_update() {
  local password
  password=$(secret "Twenty Recap update key")
  rm -f "$1.sig"
  TAURI_SIGNING_PRIVATE_KEY_PATH=$update_key TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$password \
    node_modules/.bin/tauri signer sign --app-version "$2" "$1" >/dev/null
  [[ -s "$1.sig" ]] || { echo "error: $1 was not signed" >&2; return 1; }
}

# What the build is made from: the commit, or "changed" when some file differs from it.
source_state() {
  local changes
  changes=$(git status --porcelain) && [[ -z $changes ]] && git rev-parse HEAD || echo changed
}

# record_build <source_state at the start> <program> <file>…: writes <file>.build for release.py, which publishes only
# what was made from the published source: commit, SHA-256 of the program, SHA-256 of the file.
record_build() {
  local from=$1 program=$2 file
  shift 2
  [[ $(source_state) == "$from" ]] || from=changed
  for file in "$@"; do
    printf '%s\n' "$from" "$(shasum -a 256 <"$program" | cut -d' ' -f1)" "$(shasum -a 256 <"$file" | cut -d' ' -f1)" >"$file.build"
  done
}

# The version of the app, as in tauri.conf.json.
app_version() { node -p 'require("./src-tauri/tauri.conf.json").version'; }
