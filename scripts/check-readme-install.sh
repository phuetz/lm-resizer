#!/usr/bin/env sh
set -eu

root="$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)"
cd "$root"

fail=0

for phrase in "after the v0.2.3 release" "Once the v0.2.3 release" "Build from source now" "après la publication de v0.2.3" "Une fois la release v0.2.3"; do
    if grep -qF "$phrase" README.md README.fr.md docs/GUIDE.md docs/GUIDE.fr.md 2>/dev/null; then
        printf "Erreur : la phrase '%s' a été trouvée dans le README ou le guide.\n" "$phrase" >&2
        fail=1
    fi
done

# The version checker distinguishes candidate-only source installation from
# signed release download commands and checks the prepared release-guide text.
node scripts/check-release-version.cjs || fail=1
if grep -q "^release_spki_der=''[[:space:]]*$" install.sh; then
    version=$(sed -n 's/^version = "\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)
    for file in README.md README.fr.md docs/index.html; do
        case "$file" in
            README.fr.md) banner="Version candidate $version, non publiée" ;;
            *) banner="Release candidate $version, unpublished" ;;
        esac
        if ! grep -qF "$banner" "$file"; then
            printf >&2 '%s\n' "$file: missing '$banner'"
            fail=1
        fi
        if grep -Eq 'https://raw[.]githubusercontent[.]com/phuetz/lm-resizer/v[^ /]+/install[.](sh|ps1)' "$file"; then
            printf >&2 '%s\n' "Unavailable signed download offered by $file"
            fail=1
        fi
    done
fi

if [ "$fail" -eq 1 ]; then
    exit 1
fi

printf "Vérification README install : OK\n"
