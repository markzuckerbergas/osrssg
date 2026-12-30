#!/usr/bin/env bash
# Builds the web bundle: web/pkg (wasm module and JS glue) and web/assets (the files listed in
# web/assets.txt), then prints the size of the .wasm. Serve web/ with any static file server.
#
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the version in Cargo.lock.
# wasm-opt (binaryen) is used when it is on PATH. Cargo 1.101 or newer keeps local paths out of
# the .wasm; an older cargo still builds, with a note.
set -euo pipefail
cd "$(dirname "$0")/.."

out=web/pkg
wasm=$out/game_bg.wasm

# The CLI writes the JS glue and the crate writes the imports the glue must satisfy.
# With different versions the page fails at load with a LinkError.
want=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/[^0-9.]/, ""); print; exit }' Cargo.lock)
have=$(wasm-bindgen --version 2>/dev/null | awk '{ print $2 }') || true
if [ "$have" != "$want" ]; then
  echo "error: wasm-bindgen CLI is ${have:-not installed}, but Cargo.lock needs $want." >&2
  echo "       Install it with: cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi

# trim-paths keeps this machine's folder names out of the binary. It is passed here and not set
# in Cargo.toml because cargo older than 1.101 rejects a manifest that contains the key.
trim=(--config 'profile.wasm-release.trim-paths="all"')
cargo_minor=$(cargo --version | sed -n 's/^cargo 1\.\([0-9]*\)\..*/\1/p')
if [ "${cargo_minor:-0}" -lt 101 ]; then
  echo "note: $(cargo --version) is older than 1.101; local paths stay in the .wasm." >&2
  trim=()
fi

cargo build --profile wasm-release --target wasm32-unknown-unknown ${trim[@]+"${trim[@]}"}

# Ask cargo where it built: CARGO_TARGET_DIR or a config file can move the target folder.
target_dir=$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
built=$target_dir/wasm32-unknown-unknown/wasm-release/osrssg.wasm
if [ ! -f "$built" ]; then
  echo "error: cargo reported no build output at $built" >&2
  exit 1
fi

# Start clean so that nothing from an earlier build or an earlier asset list is served.
rm -rf "$out" web/assets
mkdir -p web/assets

# The profile keeps the name section (strip = "debuginfo"); it is 30 MB and is dropped here.
wasm-bindgen --target web --no-typescript --remove-name-section --remove-producers-section \
  --out-dir "$out" --out-name game "$built"

if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz "$wasm" -o "$wasm"
else
  echo "note: wasm-opt is not on PATH; skipping it leaves the .wasm about 15% larger." >&2
fi

# The loader page needs the uncompressed size for its progress bar.
bytes=$(wc -c < "$wasm" | tr -d ' ')
echo "export const WASM_BYTES = $bytes;" > "$out/meta.js"

while IFS= read -r path || [ -n "$path" ]; do
  case "$path" in '' | '#'*) continue ;; esac
  mkdir -p "web/assets/$(dirname "$path")"
  cp "assets/$path" "web/assets/$path"
done < web/assets.txt

gz() { gzip "-$1" -c "$wasm" | wc -c | tr -d ' '; }
echo "$wasm: raw $bytes bytes, gzip -9 $(gz 9) bytes, gzip -5 $(gz 5) bytes (GitHub Pages serves about gzip -5)"
