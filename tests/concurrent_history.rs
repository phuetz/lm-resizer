use std::{
    fs::OpenOptions,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

#[test]
fn exec_history_waits_for_an_existing_writer_lock() {
    let root = tempfile::tempdir().unwrap();
    let history = root.path().join("exec-history.jsonl");
    let marker = root.path().join("producer-finished");
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(windows)]
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let guard = options.open(&history).unwrap();
    guard.lock().unwrap();

    let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    command
        .env("HOME", root.path())
        .env("USERPROFILE", root.path())
        .env("LM_RESIZER_STATE_DIR", root.path())
        .env("LM_RESIZER_TRACKING", "1")
        .env_remove("LM_RESIZER_STORE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args(["exec", "--json", "--"]);
    #[cfg(unix)]
    command.args([
        "sh",
        "-c",
        "printf ready > \"$1\"",
        "sh",
        marker.to_str().unwrap(),
    ]);
    #[cfg(windows)]
    command.args([
        "cmd",
        "/D",
        "/C",
        &format!("echo ready>\"{}\"", marker.display()),
    ]);
    let mut child = command.spawn().unwrap();

    let deadline = Instant::now() + Duration::from_secs(8);
    while !marker.exists() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(20));
    }
    let producer_finished = marker.exists();
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut finished_early = false;
    while Instant::now() < deadline {
        if child.try_wait().unwrap().is_some() {
            finished_early = true;
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let bytes_under_lock = std::fs::metadata(&history).unwrap().len();
    guard.unlock().unwrap();
    let output = child.wait_with_output().unwrap();

    assert!(producer_finished, "producer did not start");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        !finished_early,
        "writer ignored the existing exclusive lock"
    );
    assert_eq!(bytes_under_lock, 0, "record was written while locked");
    let content = std::fs::read_to_string(history).unwrap();
    assert_eq!(content.lines().count(), 1);
    let row: serde_json::Value = serde_json::from_str(content.trim()).unwrap();
    assert_eq!(row["exit_code"], 0);
}

#[test]
fn simultaneous_execs_write_complete_json_lines() {
    let root = tempfile::tempdir().unwrap();
    let mut children = Vec::new();
    for _ in 0..16 {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
        command
            .env("HOME", root.path())
            .env("USERPROFILE", root.path())
            .env("LM_RESIZER_STATE_DIR", root.path())
            .env("LM_RESIZER_TRACKING", "1")
            .env_remove("LM_RESIZER_STORE")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .args(["exec", "--json", "--"]);
        #[cfg(unix)]
        command.args(["sh", "-c", "printf x"]);
        #[cfg(windows)]
        command.args(["cmd", "/D", "/C", "echo x"]);
        children.push(command.spawn().unwrap());
    }
    let outputs: Vec<_> = children
        .into_iter()
        .map(|child| child.wait_with_output().unwrap())
        .collect();
    for output in outputs {
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let history = std::fs::read_to_string(root.path().join("exec-history.jsonl")).unwrap();
    let rows: Vec<serde_json::Value> = history
        .lines()
        .map(|line| serde_json::from_str(line).expect("every record is valid JSON"))
        .collect();
    assert_eq!(rows.len(), 16);
    assert!(rows.iter().all(|row| row["exit_code"] == 0));
}
