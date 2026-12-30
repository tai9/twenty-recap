# Sourced by the release builds: keeps this machine's folder names (and so the user name) out of the shipped binary,
# where Rust would put the source paths of panic messages. A later rule wins over an earlier one.
remap_paths() {
  local repo target flags=() pair
  repo=$PWD
  target=${CARGO_TARGET_DIR:-$repo/src-tauri/target}
  for pair in "$HOME=/home" "${CARGO_HOME:-$HOME/.cargo}=/cargo" "$repo=/src" "$target=/target"; do
    flags+=("--remap-path-prefix=$pair")
  done
  # The encoded form is split at this separator, so paths with spaces survive.
  local IFS=$'\x1f'
  export CARGO_ENCODED_RUSTFLAGS="${flags[*]}"
}
