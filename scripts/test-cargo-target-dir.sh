#!/usr/bin/env sh
# The release chain must read the binaries Cargo has just built, including
# when Cargo chooses its target directory from configuration (G2).
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
fail=0

elsewhere="$(cd "$(mktemp -d)" && pwd -P)"
trap 'rmdir "$elsewhere" 2>/dev/null || true' EXIT INT TERM
# Cargo may report a path with "..". Its test binaries embed that spelling,
# while the wrapped process uses the physical executable path.
got="$(CARGO_TARGET_DIR="$elsewhere/../$(basename -- "$elsewhere")" "$root/scripts/cargo-target-dir.sh")"
if [ "$got" != "$elsewhere" ]; then
  printf >&2 'cargo-target-dir.sh did not resolve CARGO_TARGET_DIR: got %s, expected %s\n' "$got" "$elsewhere"
  fail=1
fi
expected="$(cd "$root" && env -u CARGO_TARGET_DIR cargo metadata --format-version 1 --no-deps \
  | python3 -c 'import json, os, sys; print(os.path.realpath(json.load(sys.stdin)["target_directory"]))')"
got="$(env -u CARGO_TARGET_DIR "$root/scripts/cargo-target-dir.sh")"
if [ "$got" != "$expected" ]; then
  printf >&2 'cargo-target-dir.sh disagrees with Cargo: got %s, expected %s\n' "$got" "$expected"
  fail=1
fi

# No release script may read a hard-coded target/ path.
for script in check-release.sh package-release.sh smoke-proxy-preview.sh build-wasm.sh check-cli-reference.sh; do
  if grep -n -E '(^|[^$A-Za-z_])target/release|\$root/target/' "$root/scripts/$script" >&2; then
    printf >&2 'scripts/%s: hard-coded target path (use scripts/cargo-target-dir.sh)\n' "$script"
    fail=1
  fi
done

[ "$fail" -eq 0 ] || exit 1
printf '%s\n' 'Release scripts follow the Cargo target directory'
