#!/bin/sh
# Install a prebuilt lm-resizer binary, signed by the maintainer. No Rust toolchain needed.
set -eu

version="${LM_RESIZER_VERSION:-0.2.10}"
case "$version" in
  ''|*[!0-9A-Za-z.+-]*) echo "invalid version: $version" >&2; exit 2 ;;
esac

os="$(uname -s)"
arch="$(uname -m)"
case "$os:$arch" in
  Linux:x86_64) platform=linux-x86_64 ;;
  Darwin:x86_64) platform=darwin-x86_64 ;;
  Darwin:arm64) platform=darwin-arm64 ;;
  *) echo "unsupported platform: $os/$arch" >&2; exit 2 ;;
esac

# Public key of the release signatures (RSA-3072, PKCS#1 v1.5 over SHA-256), base64 DER
# SubjectPublicKeyInfo. The maintainer holds the private key outside GitHub and signs each
# archive before publishing the release (docs/RELEASE.md). The .sha256 file comes from the same
# release as the archive: it detects a damaged download, not a replaced one. Only this signature
# ties the archive to the maintainer. Set by scripts/set-release-key.sh; same key in install.ps1.
release_spki_der='MIIBojANBgkqhkiG9w0BAQEFAAOCAY8AMIIBigKCAYEAwKrx6Y1WFfGgBGEm+rIc9mW92je7hI/7CX4id5Q6/Nwfqjq+LKd2X2KOyfA62qDsFLte2dBFA5/4TSNmUtgnaaI238GJCa5oQzWDBfP7/Y6FCVLFmy0Cifuz+Pm9sK24XGPa9VsIbbmgbf96e3z3lN+rwM8hy4UWo3JFX1ZZCqfexQF6V5mfA4uz/wf6Rq33jnMH1be/3Ta3g3l2oBsVrOOJqHbzUDKmVNcJDKOqXMnt9QG2ghcyCvkIyoCGJMzvCp9loalL2W2My4NXNyBm3ZdQo7gr54caJqlyuhQn+YXIMCklf0OFy6Nt9AJjUa4gKsFwN/C5l4yUZMHAx0DaKeJO2Ph/cTPu25IqoBk/jERAZiddFvhvUkXnmGjKJTXPKTN6ajouxOihTmCWrWqBxnFNw37qNnrNeuLjrvIE9TXjPOGKFACe8zMcSwdhlLu3B9dFddv0D9yyWMngxNqRkQTMBMWsr6EB6w0pZgjvi9+migCxupEWnm97I9gUBKWbAgMBAAE='
if [ -z "$release_spki_der" ]; then
  echo "RELEASE_KEY_NOT_CONFIGURED: this copy of install.sh carries no release signing key: it cannot verify any archive." >&2
  echo "Use the install.sh of a published release tag, or build from source (see the README)." >&2
  exit 1
fi
if ! command -v openssl >/dev/null 2>&1; then
  echo "openssl is required to verify the release signature." >&2
  echo "Install it first, for example: apt-get install -y openssl (Debian/Ubuntu) or apk add openssl (Alpine)." >&2
  exit 1
fi

archive="lm-resizer-$version-$platform.tar.gz"
base="${LM_RESIZER_RELEASE_BASE_URL:-https://github.com/phuetz/lm-resizer/releases/download/v$version}"
base="${base%/}"
dest_dir="${LM_RESIZER_INSTALL_DIR:-$HOME/.local/bin}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

# curl, or wget when curl is absent (minimal Debian/Ubuntu/Alpine images ship
# neither by default). The installer itself only needs POSIX sh, tar, gzip and openssl.
fetch() {
  if command -v curl >/dev/null 2>&1; then
    curl -fsSL "$1" -o "$2"
  elif command -v wget >/dev/null 2>&1; then
    wget -q -O "$2" "$1"
  else
    echo "curl or wget is required to download $1" >&2
    echo "Install one first, for example: apt-get install -y curl ca-certificates (Debian/Ubuntu) or apk add curl (Alpine)." >&2
    exit 1
  fi
}
fetch "$base/$archive" "$tmp/$archive" || { echo "download failed: $base/$archive" >&2; exit 1; }
fetch "$base/$archive.sha256" "$tmp/$archive.sha256" || { echo "download failed: $base/$archive.sha256" >&2; exit 1; }
fetch "$base/$archive.sig" "$tmp/$archive.sig" || { echo "download failed: $base/$archive.sig (unsigned archive)" >&2; exit 1; }
expected=""
named=""
read -r expected named < "$tmp/$archive.sha256" || true
cr="$(printf '\r')"
named="${named%"$cr"}"
if [ -z "$expected" ] || [ -z "$named" ]; then
  echo "invalid checksum file: $tmp/$archive.sha256" >&2
  exit 1
fi
if [ "$named" != "$archive" ]; then
  echo "checksum filename mismatch: $named" >&2
  exit 1
fi
if ! printf '%s\n' "$expected" | grep -Eq '^[0-9a-fA-F]{64}$'; then
  echo "invalid checksum" >&2
  exit 1
fi
if command -v sha256sum >/dev/null 2>&1; then
  actual="$(sha256sum "$tmp/$archive" | cut -d ' ' -f 1)"
elif command -v shasum >/dev/null 2>&1; then
  actual="$(shasum -a 256 "$tmp/$archive" | cut -d ' ' -f 1)"
else
  echo "sha256sum or shasum is required" >&2
  exit 1
fi
if [ "$actual" != "$expected" ]; then
  echo "SHA-256 mismatch for $archive" >&2
  exit 1
fi
# Before extracting or running anything from the archive.
{
  echo "-----BEGIN PUBLIC KEY-----"
  printf '%s\n' "$release_spki_der" | fold -w 64
  echo "-----END PUBLIC KEY-----"
} > "$tmp/release-key.pem"
if ! openssl dgst -sha256 -verify "$tmp/release-key.pem" -signature "$tmp/$archive.sig" "$tmp/$archive" >"$tmp/verify.log" 2>&1; then
  echo "signature verification failed for $archive: it was not signed by the lm-resizer release key" >&2
  exit 1
fi

folder="lm-resizer-$version-$platform"
tar -xzf "$tmp/$archive" -C "$tmp" "$folder/lm-resizer"
status=0
reported="$("$tmp/$folder/lm-resizer" --version 2>"$tmp/run.err")" || status=$?
if [ "$status" -ne 0 ]; then
  echo "the downloaded lm-resizer binary cannot run on this machine (exit $status):" >&2
  cat "$tmp/run.err" >&2
  echo "Linux binaries are built static (musl) and need no glibc, libstdc++ or system library." >&2
  if [ "$os" = "Linux" ]; then
    echo "If you see 'not found' or 'Exec format error': check that this is a 64-bit x86_64 system (uname -m gives $arch)," >&2
    echo "that you did not install an older release built against glibc, and that the file system is not mounted noexec." >&2
  fi
  echo "Alternative: build from source (see the README, section Install from source)." >&2
  exit 1
fi
if [ "$reported" != "lm-resizer $version" ]; then
  echo "archive has unexpected binary version: $reported" >&2
  exit 1
fi
mkdir -p "$dest_dir"
staged="$dest_dir/.lm-resizer.$$.new"
trap 'rm -f "$staged"; rm -rf "$tmp"' EXIT HUP INT TERM
install -m 755 "$tmp/$folder/lm-resizer" "$staged"
mv -f "$staged" "$dest_dir/lm-resizer"
trap 'rm -rf "$tmp"' EXIT HUP INT TERM
"$dest_dir/lm-resizer" --version
echo "Installed $dest_dir/lm-resizer"
case ":$PATH:" in
  *":$dest_dir:"*) ;;
  *) echo "Add $dest_dir to PATH to run lm-resizer by name, for this shell and future ones:"
     echo "  export PATH=\"$dest_dir:\$PATH\"" ;;
esac
