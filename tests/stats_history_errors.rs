use std::process::Command;

#[test]
fn stats_reports_an_unreadable_history_in_every_output_mode() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    std::fs::create_dir(&state).unwrap();
    // A directory is a portable way to make this path unreadable as a file,
    // even when the test happens to run with elevated permissions.
    std::fs::create_dir(state.join("exec-history.jsonl")).unwrap();
    for mode in ["--json", "--markdown", "--history"] {
        let output = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("HOME", root.path())
            .env("USERPROFILE", root.path())
            .env("LM_RESIZER_STATE_DIR", &state)
            .env_remove("LM_RESIZER_STORE")
            .args(["stats", mode])
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "{mode} silently accepted unreadable history"
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("exec-history.jsonl"),
            "{mode}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn learn_reports_an_unreadable_history() {
    let root = tempfile::tempdir().unwrap();
    let state = root.path().join("state");
    let project = root.path().join("project");
    std::fs::create_dir(&state).unwrap();
    std::fs::create_dir(&project).unwrap();
    std::fs::create_dir(state.join("exec-history.jsonl")).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("HOME", root.path())
        .env("USERPROFILE", root.path())
        .env("LM_RESIZER_STATE_DIR", &state)
        .env_remove("LM_RESIZER_STORE")
        .args([
            "learn",
            "--project-dir",
            project.to_str().unwrap(),
            project.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "learn silently accepted unreadable history"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("exec-history.jsonl"),
        "learn stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
