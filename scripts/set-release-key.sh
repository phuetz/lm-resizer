#!/bin/sh
# Grave la clé publique de signature des releases dans install.sh et install.ps1 (même valeur :
# SubjectPublicKeyInfo DER en base64). La clé privée reste chez le mainteneur, hors GitHub ; voir
# docs/RELEASE.md. Affiche l'empreinte SHA-256 de la clé, à publier hors de GitHub.
#
#   scripts/set-release-key.sh CLE-PUBLIQUE.pem [install.sh install.ps1]
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
[ "$#" -ge 1 ] || { echo "usage: $0 PUBLIC-KEY.pem [install.sh install.ps1]" >&2; exit 2; }
public="$1"
sh_file="${2:-$root/install.sh}"
ps_file="${3:-$root/install.ps1}"

# RSA d'au moins 3072 bits : install.ps1 ne sait vérifier que RSA (PKCS#1 v1.5, SHA-256).
bits="$(openssl rsa -pubin -in "$public" -noout -text 2>/dev/null |
  sed -n 's/.*Public-Key: (\([0-9][0-9]*\) bit).*/\1/p')"
if [ -z "$bits" ] || [ "$bits" -lt 3072 ]; then
  echo "$public is not an RSA public key of at least 3072 bits" >&2
  exit 1
fi
key="$(openssl rsa -pubin -in "$public" -pubout -outform DER 2>/dev/null | openssl base64 -A)"
case "$key" in
  ''|*[!A-Za-z0-9+/=]*) echo "could not encode $public" >&2; exit 1 ;;
esac

# Remplace la seule ligne de clé de chaque installeur ; le mode du fichier et sa fin de ligne
# (install.ps1 est extrait en CRLF, .gitattributes) sont gardés.
replace() {
  file="$1" pattern="$2"
  tmp="$file.set-release-key.$$"
  if ! awk -F"'" -v pattern="$pattern" -v key="$key" '
    { text = $0; cr = ""; if (sub(/\r$/, "", text)) cr = "\r" }
    text ~ pattern { print $1 FS key FS cr; found++; next }
    { print }
    END { exit found == 1 ? 0 : 1 }' "$file" > "$tmp"; then
    rm -f "$tmp"
    echo "$file: expected one line matching $pattern" >&2
    exit 1
  fi
  cat "$tmp" > "$file"
  rm -f "$tmp"
}
# Preserve the assignment name when checking an earlier installer.
replace "$sh_file" "^(release_spki_der|release_key)='[A-Za-z0-9+/=]*'\$"
replace "$ps_file" "^[\$](releaseSpkiDer|releaseKey) = '[A-Za-z0-9+/=]*'\$"

fingerprint="$(openssl rsa -pubin -in "$public" -pubout -outform DER 2>/dev/null | openssl dgst -sha256 | sed 's/^.*= *//')"
echo "release key ($bits bits) set in $sh_file and $ps_file"
echo "SHA-256 of the key (publish it outside GitHub): $fingerprint"
