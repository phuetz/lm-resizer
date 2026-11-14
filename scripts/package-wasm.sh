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
npm pack --pack-destination "$dist"
version="$(node -p "require('./package.json').version")"
python3 "$root/scripts/check-third-party-notices.py" --artifact "$dist/phuetz-lm-resizer-$version.tgz"
printf '%s\n' "WASM npm package artifact written to $dist"
