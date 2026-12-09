use std::process::Command;

fn proxy(args: &[&str]) -> std::process::Output {
    let dir = tempfile::tempdir().expect("tempdir");
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("HOME", dir.path())
        .env("USERPROFILE", dir.path())
        .env("LM_RESIZER_STATE_DIR", dir.path().join("state"))
        .env_remove("LM_RESIZER_STORE")
        .arg("mcp-proxy")
        .args(args)
        .output()
        .expect("run mcp-proxy")
}

#[test]
fn rejects_unknown_option_before_separator() {
    let bin = env!("CARGO_BIN_EXE_lm-resizer");
    let output = proxy(&["--no-ccr", "--", bin, "--version"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("unknown option '--no-ccr' for mcp-proxy; options go before `--`"),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn accepts_separator_and_upstream_options() {
    let bin = env!("CARGO_BIN_EXE_lm-resizer");
    let output = proxy(&["--", bin, "--version"]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn accepts_no_separator() {
    let bin = env!("CARGO_BIN_EXE_lm-resizer");
    let output = proxy(&[bin, "--version"]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
