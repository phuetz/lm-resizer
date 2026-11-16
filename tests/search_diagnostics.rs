use std::process::Command;

#[test]
fn exec_rg_preserves_diagnostics_in_long_results() {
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
