use std::process::Command;

/// Vrai si ripgrep se lance. Seule son absence fait sauter le test, avec un message sur stderr :
/// un `rg` présent qui échoue fait échouer le test. Sous Windows, ripgrep n'est souvent pas
/// installé (essai réel du 23/11/2026, G4 : `cargo test --workspace` sortait en échec).
fn ripgrep_available(test: &str) -> bool {
    use std::io::Write;
    match Command::new("rg").arg("--version").output() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Écriture directe : visible même quand libtest capture les sorties des tests réussis.
            writeln!(
                std::io::stderr().lock(),
                "[SKIP] {test} : ripgrep (rg) absent du PATH ; installez-le pour lancer ce test"
            )
            .unwrap();
            false
        }
        _ => true,
    }
}

#[test]
fn exec_rg_preserves_diagnostics_in_long_results() {
    if !ripgrep_available("exec_rg_preserves_diagnostics_in_long_results") {
        return;
    }
    let temp = tempfile::tempdir().unwrap();
    let src = temp.path().join("src");
    std::fs::create_dir(&src).unwrap();
    let mut text = (0..500)
        .map(|i| format!("ordinary match {i} {}\n", "x".repeat(60)))
        .collect::<String>();
    text.push_str("ERROR: broken\n");
    std::fs::write(src.join("file.rs"), &text).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .current_dir(temp.path())
        .env("HOME", temp.path())
        .env("LM_RESIZER_STATE_DIR", temp.path().join("state"))
        .args([
            "exec",
            "--",
            "rg",
            "-C1",
            "--line-number",
            "ordinary|ERROR",
            "src",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output.status);
    let view = String::from_utf8(output.stdout).unwrap();
    assert!(view.contains("ERROR: broken"), "diagnostic perdu : {view}");
    assert!(view.len() < text.len());
}
