#!/usr/bin/env sh
# The release chain must read the binaries Cargo has just built, wherever
# CARGO_TARGET_DIR puts them (field test of 2026-11-23, G2).
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
fail=0

elsewhere="$(mktemp -d)"
trap 'rmdir "$elsewhere" 2>/dev/null || true' EXIT INT TERM
got="$(CARGO_TARGET_DIR="$elsewhere" "$root/scripts/cargo-target-dir.sh")"
if [ "$got" != "$elsewhere" ]; then
  printf >&2 'cargo-target-dir.sh ignores CARGO_TARGET_DIR: got %s, expected %s\n' "$got" "$elsewhere"
  fail=1
fi
got="$(env -u CARGO_TARGET_DIR "$root/scripts/cargo-target-dir.sh")"
case "$got" in
  */target) ;;
  *) printf >&2 'cargo-target-dir.sh default is not <workspace>/target: %s\n' "$got"; fail=1 ;;
esac

# No release script may read a hard-coded target/ path.
for script in check-release.sh package-release.sh smoke-proxy-preview.sh build-wasm.sh check-cli-reference.sh; do
  if grep -n -E '(^|[^$A-Za-z_])target/release|\$root/target/' "$root/scripts/$script" >&2; then
    printf >&2 'scripts/%s: hard-coded target path (use scripts/cargo-target-dir.sh)\n' "$script"
    fail=1
  fi
done

[ "$fail" -eq 0 ] || exit 1
printf '%s\n' 'Release scripts follow the Cargo target directory'
