#!/usr/bin/env sh
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
# macOS ships BSD tar as tar, and GNU tar as gtar on the release runners.
# Both archive passes need GNU metadata normalization; fail before building if
# neither command supports it.
archive_tar=tar
if ! tar --version 2>/dev/null | grep -q 'GNU tar'; then
  archive_tar=gtar
  if ! gtar --version 2>/dev/null | grep -q 'GNU tar'; then
    printf >&2 '%s\n' 'GNU tar is required (tar or gtar); install GNU tar before packaging'
    exit 1
  fi
fi
# Source exports have no commit metadata. Require an explicit timestamp rather
# than accidentally discovering an enclosing checkout's history.
if [ "${SOURCE_DATE_EPOCH+x}" = x ]; then
  commit_date="$SOURCE_DATE_EPOCH"
elif [ -e "$root/.git" ] && commit_date="$(git -C "$root" show -s --format=%ct HEAD)"; then
  :
else
  printf >&2 '%s\n' 'SOURCE_DATE_EPOCH is required when packaging a source export without Git metadata'
  exit 1
fi
case "$commit_date" in
  ''|*[!0-9]*)
    printf >&2 '%s\n' 'SOURCE_DATE_EPOCH must be a non-negative integer (Unix seconds)'
    exit 1
    ;;
esac
python3 "$root/scripts/check-third-party-notices.py"
version="$(cargo metadata --format-version 1 --no-deps | sed -n 's/.*"name":"lm-resizer","version":"\([^"]*\)".*/\1/p')"
if [ -z "$version" ]; then
  version="$(grep -m1 '^version = ' "$root/Cargo.toml" | sed 's/version = "\(.*\)"/\1/')"
fi

# LM_RESIZER_BINARY: a binary built elsewhere (the static Linux build, see
# scripts/build-linux-static.sh). Otherwise build the native one.
if [ -n "${LM_RESIZER_BINARY:-}" ]; then
  bin="$LM_RESIZER_BINARY"
else
  node "$root/scripts/build-release-artifact.cjs" native
  bin="$("$root/scripts/cargo-target-dir.sh")/release/lm-resizer"
fi
if [ ! -x "$bin" ]; then
  printf >&2 '%s\n' "release binary not found: $bin"
  exit 1
fi
# A published Linux archive must run on any x86_64 distribution: refuse a binary
# that needs a dynamic loader (glibc/musl) or shared libraries.
if [ "${LM_RESIZER_REQUIRE_STATIC:-}" = "1" ]; then
  if readelf -lW "$bin" | grep -q 'INTERP' || readelf -d "$bin" 2>/dev/null | grep -q 'NEEDED'; then
    printf >&2 '%s\n' "refusing to package $bin: it is dynamically linked (run scripts/build-linux-static.sh)"
    exit 1
  fi
fi
"$root/scripts/check-wasm-package.sh"
"$root/scripts/release-evidence.sh"

dist="$root/dist"
stage="$dist/lm-resizer-$version-$(uname -s | tr '[:upper:]' '[:lower:]')-$(uname -m)"
rm -rf "$stage"
mkdir -p "$stage"
cp "$bin" "$stage/lm-resizer"
# Only what an end user needs: the binary, its documentation and the agent skills.
# Development material (workflows, fixtures, examples, build scripts, WASM package) stays in the repository.
for f in LICENSE THIRD-PARTY-NOTICES README.md README.fr.md CHANGELOG.md CONTRIBUTING.md SECURITY.md; do
  cp "$root/$f" "$stage/"
done
mkdir -p "$stage/docs" "$stage/scripts"
for f in GUIDE.md GUIDE.fr.md FAQ.md FAQ.fr.md KNOWN-MISSES.md KNOWN-MISSES.fr.md CLAUDE_CODEX.md CLI-REFERENCE.md AGENT_HOOKS.md WINDOWS.md TOKEN-STATISTICS.md PROXY-MCP.md; do
  cp "$root/docs/$f" "$stage/docs/"
done
mkdir -p "$stage/docs/plaquette"
cp "$root"/docs/plaquette/*.pdf "$root"/docs/plaquette/*.webp "$stage/docs/plaquette/"
cp -R "$root/skills" "$stage/"
cp "$root/scripts/install-grok-skill.sh" "$stage/scripts/"
cp "$root/dist/release-evidence.json" "$stage/"

tarball="$stage.tar.gz"
rm -f "$tarball"
"$archive_tar" --owner=0 --group=0 --numeric-owner --sort=name --mtime="@$commit_date" -C "$dist" -czf "$tarball" "$(basename "$stage")"
"$root/scripts/release-evidence.sh"
"$root/scripts/generate-checksums.sh"
cp "$root/dist/release-evidence.json" "$stage/"
rm -f "$tarball"
"$archive_tar" --owner=0 --group=0 --numeric-owner --sort=name --mtime="@$commit_date" -C "$dist" -czf "$tarball" "$(basename "$stage")"
"$root/scripts/generate-checksums.sh"
if command -v sha256sum >/dev/null 2>&1; then
  sha256sum "$tarball" | sed "s#  $dist/#  #" > "$tarball.sha256"
else
  shasum -a 256 "$tarball" | sed "s#  $dist/#  #" > "$tarball.sha256"
fi
python3 "$root/scripts/check-third-party-notices.py" --artifact "$tarball"
printf '%s\n' "Packaged $tarball"
