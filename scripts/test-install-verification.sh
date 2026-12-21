#!/bin/sh
# Banc de l'installeur POSIX : format de la somme .sha256 et signature des archives (audit de
# sécurité du 21/10/2026, C2). Une archive et sa somme remplacées ensemble — qui remplace l'une
# remplace l'autre, schéma de la CLI OVHcloud du 19/10 — ne doivent être ni installées ni
# exécutées : le faux binaire écrit dans un témoin à chaque lancement.
#
#   scripts/test-install-verification.sh [INSTALLEUR]   (défaut : install.sh du dépôt)
#
# Rejoué contre l'install.sh de 8ad9f9b (somme seule), il doit échouer.
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
installer="${1:-$root/install.sh}"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

version="0.0.1"
case "$(uname -s):$(uname -m)" in
  Linux:x86_64) platform=linux-x86_64 ;;
  Darwin:x86_64) platform=darwin-x86_64 ;;
  Darwin:arm64) platform=darwin-arm64 ;;
  *) echo "unsupported platform: $(uname -s)/$(uname -m)" >&2; exit 0 ;;
esac
archive="lm-resizer-$version-$platform.tar.gz"
folder="lm-resizer-$version-$platform"
marker="$tmp/marker"

sha256() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum "$1" | cut -d ' ' -f 1
  else shasum -a 256 "$1" | cut -d ' ' -f 1; fi
}

openssl genrsa -out "$tmp/release.key" 3072 2>/dev/null
openssl rsa -in "$tmp/release.key" -pubout -out "$tmp/release.pub" 2>/dev/null
openssl genrsa -out "$tmp/attacker.key" 3072 2>/dev/null

# L'installeur testé reçoit la clé de ce banc : copie, jamais le fichier du dépôt.
# A read-only checkout must still produce writable test copies.
cat "$installer" > "$tmp/install.sh"
keyed=0
if grep -Eq "^(release_spki_der|release_key)='" "$tmp/install.sh"; then
  cat "$root/install.ps1" > "$tmp/install.ps1"
  sh "$root/scripts/set-release-key.sh" "$tmp/release.pub" "$tmp/install.sh" "$tmp/install.ps1" >/dev/null
  keyed=1
fi

# Archive au format des releases ; son binaire note chaque lancement dans le témoin.
make_release() {
  dir="$1" label="$2"
  mkdir -p "$dir/src/$folder"
  cat > "$dir/src/$folder/lm-resizer" <<EOF
#!/bin/sh
echo "$label args=\$*" >> "$marker"
echo "lm-resizer $version"
EOF
  chmod +x "$dir/src/$folder/lm-resizer"
  tar -czf "$dir/$archive" -C "$dir/src" "$folder"
  rm -rf "$dir/src"
  printf '%s  %s\n' "$(sha256 "$dir/$archive")" "$archive" > "$dir/$archive.sha256"
}

make_release "$tmp/legit" LEGIT
if [ "$keyed" = 1 ]; then
  # L'outil du mainteneur, qui vérifie aussi la signature avec la clé de l'installeur.
  sh "$root/scripts/sign-release.sh" --key "$tmp/release.key" --dir "$tmp/legit" \
    --installer "$tmp/install.sh" >/dev/null
  # Clé chiffrée et phrase lue dans un fichier : même signature (PKCS#1 v1.5 est déterministe) ;
  # refus d'une phrase fausse et d'un fichier ouvert aux autres comptes.
  (umask 077; openssl rand -hex 24 > "$tmp/phrase"; openssl rand -hex 24 > "$tmp/wrong-phrase")
  openssl pkey -in "$tmp/release.key" -aes-256-cbc -passout "file:$tmp/phrase" -out "$tmp/locked.key"
  mkdir "$tmp/locked"
  cp "$tmp/legit/$archive" "$tmp/legit/$archive.sha256" "$tmp/locked/"
  sign_locked() {
    sh "$root/scripts/sign-release.sh" --key "$tmp/locked.key" --dir "$tmp/locked" \
      --installer "$tmp/install.sh" --passphrase-file "$1" >/dev/null 2>&1 </dev/null
  }
  if sign_locked "$tmp/wrong-phrase"; then echo "FAIL: signed with a wrong passphrase"; exit 1; fi
  chmod 644 "$tmp/phrase"
  if sign_locked "$tmp/phrase"; then echo "FAIL: accepted a passphrase file open to others"; exit 1; fi
  chmod 600 "$tmp/phrase"
  sign_locked "$tmp/phrase" || { echo "FAIL: could not sign with the passphrase file"; exit 1; }
  cmp "$tmp/legit/$archive.sig" "$tmp/locked/$archive.sig"
else
  openssl dgst -sha256 -sign "$tmp/release.key" -out "$tmp/legit/$archive.sig" "$tmp/legit/$archive"
fi

# Remplacement coordonné : archive substituée et somme recalculée, de la même origine.
make_release "$tmp/swap-unsigned" SUBSTITUTED
make_release "$tmp/swap-old-signature" SUBSTITUTED
cp "$tmp/legit/$archive.sig" "$tmp/swap-old-signature/"
make_release "$tmp/swap-attacker-signature" SUBSTITUTED
openssl dgst -sha256 -sign "$tmp/attacker.key" -out "$tmp/swap-attacker-signature/$archive.sig" \
  "$tmp/swap-attacker-signature/$archive"

failures=0
fail() { echo "FAIL: $*"; failures=$((failures + 1)); }

run() {
  name="$1" dir="$2" script="$3"
  : > "$marker"
  set +e
  env -i HOME="$tmp" PATH="/usr/bin:/bin" LM_RESIZER_VERSION="$version" \
    LM_RESIZER_RELEASE_BASE_URL="file://$dir" LM_RESIZER_INSTALL_DIR="$tmp/bin-$name" \
    sh "$script" > "$tmp/$name.log" 2>&1
  status=$?
  set -e
}

expect_installed() {
  name="$1" dir="$2"
  run "$name" "$dir" "$tmp/install.sh"
  if [ "$status" -ne 0 ] || [ ! -x "$tmp/bin-$name/lm-resizer" ]; then
    fail "$name: legitimate signed archive refused (exit $status): $(cat "$tmp/$name.log")"
  elif grep -qv '^LEGIT ' "$marker"; then
    fail "$name: unexpected binary ran: $(cat "$marker")"
  else
    echo "OK: $name installed"
  fi
}

expect_refused() {
  name="$1" dir="$2" message="$3" script="${4:-$tmp/install.sh}"
  run "$name" "$dir" "$script"
  if [ "$status" -eq 0 ]; then
    fail "$name: accepted (exit 0); the downloaded binary ran $(grep -c . "$marker") time(s): $(tr '\n' ';' < "$marker")"
  elif [ -s "$marker" ]; then
    fail "$name: refused, but only after running the downloaded binary: $(tr '\n' ';' < "$marker")"
  elif [ -e "$tmp/bin-$name/lm-resizer" ]; then
    fail "$name: refused, but a binary was installed"
  elif ! grep -Eq "$message" "$tmp/$name.log"; then
    fail "$name: refused with another message: $(cat "$tmp/$name.log")"
  else
    echo "OK: $name refused ($(head -n 1 "$tmp/$name.log"))"
  fi
}

expect_installed legit "$tmp/legit"
expect_refused swap-unsigned "$tmp/swap-unsigned" 'unsigned archive'
expect_refused swap-old-signature "$tmp/swap-old-signature" 'signature verification failed'
expect_refused swap-attacker-signature "$tmp/swap-attacker-signature" 'signature verification failed'
# L'installeur tel que livré ne connaît pas la clé de ce banc : sans clé gravée (avant que le
# mainteneur ne la crée), il refuse tout ; avec la vraie clé, la signature du banc échoue.
expect_refused as-shipped "$tmp/legit" 'carries no release signing key|signature verification failed' "$installer"

# Archive abîmée en route, somme d'origine : la somme le voit, avant la signature.
mkdir -p "$tmp/damaged"
cp "$tmp/legit/$archive.sha256" "$tmp/legit/$archive.sig" "$tmp/damaged/"
cat "$tmp/legit/$archive" > "$tmp/damaged/$archive"
printf 'x' >> "$tmp/damaged/$archive"
expect_refused damaged "$tmp/damaged" 'SHA-256 mismatch'

# Format du fichier .sha256 (ancien banc test-install-sha-format.sh).
checksum="$(sha256 "$tmp/legit/$archive")"
sha_case() {
  name="$1" content="$2" expect="$3"
  mkdir -p "$tmp/$name"
  cp "$tmp/legit/$archive" "$tmp/legit/$archive.sig" "$tmp/$name/"
  printf "%b" "$content" > "$tmp/$name/$archive.sha256"
  if [ "$expect" = ok ]; then
    expect_installed "$name" "$tmp/$name"
  else
    expect_refused "$name" "$tmp/$name" 'invalid checksum file'
  fi
}
sha_case sha-normal "$checksum  $archive\n" ok
sha_case sha-no-trailing-newline "$checksum  $archive" ok
sha_case sha-crlf "$checksum  $archive\r\n" ok
sha_case sha-empty "" refused

if [ "$failures" -ne 0 ]; then
  echo "$failures failure(s) for $installer"
  exit 1
fi
echo "All install verification tests passed for $installer"
