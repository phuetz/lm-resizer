//! Les installeurs n'acceptent qu'une archive signée par la clé de release (audit de sécurité du
//! 21/10/2026, C2). Avant : la seule référence était le `.sha256` de la même release que
//! l'archive ; qui remplaçait l'une remplaçait l'autre, et le binaire substitué était exécuté puis
//! installé. Le banc lui-même est `scripts/test-install-verification.sh` (rejoué contre
//! l'install.sh de 8ad9f9b, il échoue sur les quatre cas de substitution).
#[cfg(unix)]
use std::process::Command;

#[cfg(unix)]
#[test]
fn the_posix_installer_refuses_an_archive_not_signed_by_the_release_key() {
    let out = Command::new("sh")
        .arg("scripts/test-install-verification.sh")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn key_line<'a>(text: &'a str, prefix: &str) -> &'a str {
    let lines: Vec<&str> = text
        .lines()
        .filter_map(|line| line.strip_prefix(prefix))
        .collect();
    assert_eq!(lines.len(), 1, "une seule ligne {prefix:?} attendue");
    lines[0]
        .strip_suffix('\'')
        .unwrap_or_else(|| panic!("ligne {prefix:?} mal fermée"))
}

/// `scripts/set-release-key.sh` grave la même clé dans les deux installeurs.
#[test]
fn both_installers_carry_the_same_release_key() {
    let posix = std::fs::read_to_string("install.sh").unwrap();
    let powershell = std::fs::read_to_string("install.ps1").unwrap();
    let key = key_line(&posix, "release_spki_der='");
    assert_eq!(key, key_line(&powershell, "$releaseSpkiDer = '"));
    assert!(key
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c)));
}
