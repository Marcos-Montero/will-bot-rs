#!/usr/bin/env bash
# SPDX-License-Identifier: GPL-3.0-only
set -euo pipefail
# Cargo uses physical paths for vendored source locations, including on macOS /tmp.
cd -P -- "$(dirname "$0")/.."

bindgen_version=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3 }' Cargo.lock)
if [[ "$(wasm-bindgen --version 2>/dev/null || true)" != "wasm-bindgen $bindgen_version" ]]; then
  echo "Install the matching generator with: cargo install --locked wasm-bindgen-cli --version $bindgen_version" >&2
  exit 1
fi

# Keep host-specific registry/checkout paths out of panic locations in the module.
remaps=("--remap-path-prefix=$PWD=/will-bot-rs" "--remap-path-prefix=$PWD/vendor=/deps")
for registry in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*; do
  [[ ! -d "$registry" ]] || remaps+=("--remap-path-prefix=$registry=/deps")
done
encoded=$(printf '%s\x1f' "${remaps[@]}")
CARGO_ENCODED_RUSTFLAGS="${encoded%$'\x1f'}" cargo build --locked --release --target wasm32-unknown-unknown --lib
mkdir -p dist
target_dir=$(cargo metadata --no-deps --format-version 1 | node -pe 'JSON.parse(require("fs").readFileSync(0)).target_directory')
wasm-bindgen "$target_dir/wasm32-unknown-unknown/release/will_bot_rs.wasm" \
  --target web --out-dir dist --no-typescript
cp web/*.mjs dist/
printf '%s\n' '{"type":"module","private":true}' > dist/package.json
cp LICENSE NOTICE dist/

# A CI build from a clean checkout always carries a snapshot of its exact sources.
revision=$(git rev-parse --verify HEAD 2>/dev/null || true)
dirty=false
source_archive=null
if [[ -z "$revision" || -n "$(git status --porcelain --untracked-files=normal)" ]]; then
  dirty=true
  rm -f dist/source.tar.gz
  echo "Working tree has unpublished changes; source archive requires a clean commit." >&2
else
  python3 scripts/package-source.py
  source_archive='"source.tar.gz"'
fi
version=$(cargo metadata --no-deps --format-version 1 | node -pe 'JSON.parse(require("fs").readFileSync(0)).packages[0].version')
printf '{"version":"%s","revision":"%s","dirty":%s,"source":%s}\n' \
  "$version" "$revision" "$dirty" "$source_archive" > dist/version.json
