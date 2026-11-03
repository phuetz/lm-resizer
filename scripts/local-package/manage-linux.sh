#!/bin/sh
# Local unsigned package only. No PATH, shell profile or agent configuration changes.
set -eu
action=${1:-}
destination=${2:-}
case "$destination" in /*) ;; *) echo 'Usage: sh manage-linux.sh install|uninstall /absolute/new/directory' >&2; exit 2;; esac
files='lm-resizer LICENSE THIRD-PARTY-NOTICES LIRE-MOI.md manage-linux.sh'
case "$action" in
  install)
    source_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
    (cd "$source_dir" && sha256sum -c SHA256SUMS)
    # mkdir without -p refuses an existing destination, including an empty one.
    mkdir -- "$destination"
    for name in $files; do cp -- "$source_dir/$name" "$destination/$name"; done
    chmod 755 "$destination/lm-resizer" "$destination/manage-linux.sh"
    (cd "$destination" && sha256sum $files > INSTALLED.sha256)
    printf '%s\n' 'lm-resizer-local-unsigned-v1' > "$destination/.lmr-local"
    printf 'Installed NON SIGNÉ: %s\n' "$destination"
    ;;
  uninstall)
    cd -- "$destination"
    test "$(cat .lmr-local)" = 'lm-resizer-local-unsigned-v1'
    # Refuse changed owned files. Extra user files and all application data survive.
    test "$(wc -l < INSTALLED.sha256)" -eq 5
    for name in $files; do
      expected=$(awk -v name="$name" '$2 == name { print $1 }' INSTALLED.sha256)
      actual=$(sha256sum "$name"); actual=${actual%% *}
      test -n "$expected" && test "$expected" = "$actual"
    done
    rm -- $files INSTALLED.sha256 .lmr-local
    cd /
    if rmdir -- "$destination" 2>/dev/null; then
      echo 'Uninstalled; application data preserved.'
    else
      echo 'Uninstalled; extra user files and directory preserved.'
    fi
    ;;
  *) echo 'Expected action: install or uninstall' >&2; exit 2;;
esac
