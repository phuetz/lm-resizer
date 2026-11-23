#!/usr/bin/env sh
# Prints the physical path of Cargo's effective target directory for this workspace
# (CARGO_TARGET_DIR, build.target-dir of a .cargo/config, else <root>/target).
# Release scripts read their binaries there: a hard-coded `target/release` made
# check-release.sh check, and package-release.sh ship, a stale binary whenever
# CARGO_TARGET_DIR pointed elsewhere (field test of 2026-11-23, G2).
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
dir="$(cd "$root" && cargo metadata --format-version 1 --no-deps \
  | python3 -c 'import json, os, sys
target = json.load(sys.stdin)["target_directory"]
print(os.path.realpath(target) if target else "")')"
if [ -z "$dir" ]; then
  printf >&2 '%s\n' 'cargo metadata returned no target_directory'
  exit 1
fi
printf '%s\n' "$dir"
