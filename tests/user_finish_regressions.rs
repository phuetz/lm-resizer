//! User-facing regressions for absent programs and missing integrations.
use std::process::Command;

#[test]
fn missing_program_does_not_archive_empty_output() {
    let home = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("HOME", home.path())
        .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
        .args(["exec", "--", "lm-resizer-nonexistent-program-973246"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(127));
    let tee = home.path().join("state/tee");
    assert!(
        !tee.exists() || std::fs::read_dir(tee).unwrap().next().is_none(),
        "empty tee archive created"
    );
}

#[cfg(unix)]
#[test]
fn doctor_explains_missing_client() {
    let home = tempfile::tempdir().unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("HOME", home.path())
        .env("PATH", home.path())
        .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
        .arg("doctor")
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let line = stdout
        .lines()
        .find(|line| line.contains("MISS Claude Code"))
        .unwrap();
    assert!(line.contains("install") && line.contains("PATH"), "{line}");
    assert!(!line.contains("os error"), "{line}");
}

#[cfg(unix)]
#[test]
fn silent_commands_do_not_leave_empty_archives() {
    let home = tempfile::tempdir().unwrap();
    for (program, code) in [("true", 0), ("false", 1)] {
        for mode in ["", "--stream"] {
            let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
            command
                .env("HOME", home.path())
                .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
                .arg("exec");
            if !mode.is_empty() {
                command.arg(mode);
            }
            let output = command.args(["--", program]).output().unwrap();
            assert_eq!(output.status.code(), Some(code), "{program} {mode}");
            let tee = home.path().join("state/tee");
            assert!(
                !tee.exists() || std::fs::read_dir(tee).unwrap().next().is_none(),
                "empty tee archive from {program} {mode}"
            );
        }
    }
}
