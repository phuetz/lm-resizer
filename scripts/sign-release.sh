#!/bin/sh
# Signe les archives d'une release avec la clé privée du mainteneur, HORS de GitHub : qui peut
# remplacer les fichiers d'une release (compte, jeton, brouillon) ne peut pas refaire la signature.
# Chaque signature est vérifiée avec la clé gravée dans l'install.sh visé avant d'être gardée.
#
#   scripts/sign-release.sh --key PRIVEE.pem --tag vX.Y.Z   # brouillon GitHub : télécharge, signe, téléverse les .sig
#   scripts/sign-release.sh --key PRIVEE.pem --dir DOSSIER  # signe sur place les archives d'un dossier (hors réseau)
#
# openssl demande la phrase de passe de la clé au clavier. --passphrase-file FICHIER la lit dans un
# fichier que seul son propriétaire peut ouvrir (droits 600 ou 400), sans jamais l'afficher.
#
# Avec --dir, la clé est lue dans l'install.sh du dépôt (--installer pour un autre fichier) ;
# avec --tag, dans l'install.sh du tag. Voir docs/RELEASE.md.
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
usage() {
  echo "usage: $0 --key PRIVATE.pem (--tag vX.Y.Z | --dir DIR) [--installer install.sh] [--passphrase-file FILE]" >&2
  exit 2
}
private="" tag="" dir="" installer="" phrase=""
while [ "$#" -gt 0 ]; do
  case "$1" in
    --key) [ "$#" -ge 2 ] || usage; private="$2"; shift 2 ;;
    --tag) [ "$#" -ge 2 ] || usage; tag="$2"; shift 2 ;;
    --dir) [ "$#" -ge 2 ] || usage; dir="$2"; shift 2 ;;
    --installer) [ "$#" -ge 2 ] || usage; installer="$2"; shift 2 ;;
    --passphrase-file) [ "$#" -ge 2 ] && [ -n "$2" ] || usage; phrase="$2"; shift 2 ;;
    *) usage ;;
  esac
done
[ -n "$private" ] || usage
{ [ -n "$tag" ] && [ -z "$dir" ]; } || { [ -z "$tag" ] && [ -n "$dir" ]; } || usage

if [ -n "$phrase" ]; then
  # Une phrase lisible par d'autres comptes ne protège plus la clé.
  [ -f "$phrase" ] && [ -s "$phrase" ] || { echo "$phrase: no passphrase file" >&2; exit 1; }
  [ -z "$(find -H "$phrase" \( -perm -040 -o -perm -020 -o -perm -010 -o -perm -004 -o -perm -002 -o -perm -001 \))" ] || {
    echo "$phrase is open to other accounts: chmod 600 it first" >&2; exit 1;
  }
  case "$phrase" in /*) ;; *) phrase="$PWD/$phrase" ;; esac
fi
case "$private" in /*) ;; *) private="$PWD/$private" ;; esac

work="$(mktemp -d)"
# gh finds the repository from the current directory: always call it from this checkout.
gh_repo() { (cd "$root" && gh "$@"); }
trap 'rm -rf "$work"' EXIT HUP INT TERM

if [ -n "$tag" ]; then
  [ "$(gh_repo release view "$tag" --json isDraft --jq .isDraft)" = "true" ] || {
    echo "$tag is not a draft release: sign before publishing" >&2; exit 1;
  }
  [ -n "$installer" ] || { git -C "$root" show "$tag:install.sh" > "$work/install.sh"; installer="$work/install.sh"; }
  dir="$work/assets"
  mkdir "$dir"
  gh_repo release download "$tag" --dir "$dir" --pattern '*.tar.gz' --pattern '*.zip' \
    --pattern '*.sha256' --pattern 'SHA256SUMS'
fi
[ -n "$installer" ] || installer="$root/install.sh"

# Older tags used release_key. Refuse mixed or duplicate assignments.
key="$(awk -F"'" '
  $1 == "release_spki_der=" || $1 == "release_key=" {
    lines++
    if (NF == 3 && $3 == "" && $2 ~ /^[A-Za-z0-9+\/=]+$/) value = $2
  }
  END { if (lines == 1) print value }' "$installer")"
[ -n "$key" ] || { echo "$installer must carry one release key (scripts/set-release-key.sh)" >&2; exit 1; }
{
  echo "-----BEGIN PUBLIC KEY-----"
  printf '%s\n' "$key" | fold -w 64
  echo "-----END PUBLIC KEY-----"
} > "$work/release-key.pem"

cd "$dir"
# The draft can be edited between the workflow and this signature: compare these hashes with the
# ones printed by the workflow step "Verify every archive and prepare aggregate checksums".
if [ -n "$tag" ]; then
  echo "SHA256SUMS of the draft $tag:"
  cat SHA256SUMS
  printf 'Same hashes as in the workflow log? Type yes to sign: '
  read -r answer
  [ "$answer" = yes ] || { echo "not signed" >&2; exit 1; }
fi
if [ -f SHA256SUMS ]; then
  if command -v sha256sum >/dev/null 2>&1; then sha256sum -c SHA256SUMS; else shasum -a 256 -c SHA256SUMS; fi
fi
signed=0
for file in *.tar.gz *.zip SHA256SUMS; do
  [ -f "$file" ] || continue
  openssl dgst -sha256 -sign "$private" ${phrase:+-passin "file:$phrase"} -out "$file.sig" "$file"
  openssl dgst -sha256 -verify "$work/release-key.pem" -signature "$file.sig" "$file" >/dev/null 2>&1 || {
    echo "$file.sig does not verify with the key of $installer: wrong private key, or that installer carries another public key (scripts/set-release-key.sh)?" >&2
    rm -f "$file.sig"
    exit 1
  }
  echo "signed $file"
  signed=$((signed + 1))
done
[ "$signed" -gt 0 ] || { echo "no archive to sign in $dir" >&2; exit 1; }

if [ -n "$tag" ]; then
  gh_repo release upload "$tag" "$dir"/*.sig
  echo "Signatures uploaded to the draft $tag. Review its assets, then publish it."
fi
