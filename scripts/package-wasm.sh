#!/usr/bin/env sh
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
python3 "$root/scripts/check-third-party-notices.py"
dist="$root/dist"
mkdir -p "$dist"

"$root/scripts/build-wasm.sh"
if [ ! -f "$root/packages/wasm/lm_resizer_wasm.wasm" ]; then
  printf >&2 '%s\n' "missing WASM artifact: $root/packages/wasm/lm_resizer_wasm.wasm"
  exit 1
fi

cd "$root/packages/wasm"
pack_json="$(npm pack --json --pack-destination "$dist")"
printf '%s\n' "$pack_json"
archive_name="$(printf '%s' "$pack_json" | node "$root/scripts/npm-pack-filename.cjs")"
python3 "$root/scripts/check-third-party-notices.py" --artifact "$dist/$archive_name"
printf '%s\n' "WASM npm package artifact written to $dist"
