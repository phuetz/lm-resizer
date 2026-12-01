use std::process::Command;

fn check_failed_write(input: &str, expect_warning: Option<bool>) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".flotte/qa");
    std::fs::create_dir_all(&root).unwrap();
    let dir = tempfile::tempdir_in(root).unwrap();
    let db = dir.path().join("ccr.sqlite");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("CREATE TABLE ccr_entries (hash TEXT PRIMARY KEY, original BLOB NOT NULL, created_at INTEGER NOT NULL, ttl_seconds INTEGER NOT NULL); CREATE TRIGGER reject_insert BEFORE INSERT ON ccr_entries BEGIN SELECT RAISE(FAIL, 'synthetic failure'); END;").unwrap();
    drop(conn);
    let file = dir.path().join("input.txt");
    std::fs::write(&file, input).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .args([
            "compress",
            "--input",
            file.to_str().unwrap(),
            "--store",
            db.to_str().unwrap(),
            "--json",
        ])
        .env("HOME", dir.path())
        .env("USERPROFILE", dir.path())
        .env("LM_RESIZER_STATE_DIR", dir.path())
        .output()
        .unwrap();
    if let Some(expected) = expect_warning {
        assert_eq!(
            String::from_utf8_lossy(&result.stderr).contains("CCR"),
            expected,
            "warning should reflect an attempted failed write: {result:?}"
        );
    }
    if result.status.success() {
        let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(
            value["output"] == input,
            "input was shortened after a failed write"
        );
        assert_eq!(value["bytes_saved"], 0);
        assert_eq!(value["cache_keys"], serde_json::json!([]));
    } else {
        assert!(String::from_utf8_lossy(&result.stderr)
            .to_lowercase()
            .contains("ccr"));
    }
}

#[test]
fn refuse_failed_ccr_write_for_logs() {
    check_failed_write(
        &(0..200)
            .map(|i| format!("INFO event {i:05}\n"))
            .collect::<String>(),
        None,
    );
}

#[test]
fn refuse_failed_ccr_write_for_json_table() {
    let rows: Vec<_> = (0..100)
        .map(|i| serde_json::json!({"id": i, "message": "repeated words"}))
        .collect();
    check_failed_write(
        &serde_json::to_string(&serde_json::json!({"rows": rows})).unwrap(),
        None,
    );
}

#[test]
fn rejected_offload_warns_even_when_the_pipeline_returns_raw_input() {
    check_failed_write(&"INFO hello world\n".repeat(200), Some(true));
}

#[test]
fn unchanged_input_does_not_warn_when_no_store_write_was_needed() {
    check_failed_write("small unchanged text", Some(false));
}

#[test]
fn refuse_failed_write_even_if_same_payload_already_exists() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".flotte/qa");
    std::fs::create_dir_all(&root).unwrap();
    let dir = tempfile::tempdir_in(root).unwrap();
    let db = dir.path().join("ccr.sqlite");
    let input = serde_json::json!({"rows": (0..100).map(|i| serde_json::json!({"id": i, "message": "repeated words"})).collect::<Vec<_>>()}).to_string();
    let key = lm_resizer_core::ccr::compute_key(input.as_bytes());
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("CREATE TABLE ccr_entries (hash TEXT PRIMARY KEY, original BLOB NOT NULL, created_at INTEGER NOT NULL, ttl_seconds INTEGER NOT NULL);").unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    conn.execute(
        "INSERT INTO ccr_entries VALUES (?1, ?2, ?3, 3600)",
        rusqlite::params![key, input.as_bytes(), now],
    )
    .unwrap();
    conn.execute_batch("CREATE TRIGGER reject_insert BEFORE INSERT ON ccr_entries BEGIN SELECT RAISE(FAIL, 'synthetic failure'); END;").unwrap();
    drop(conn);
    let file = dir.path().join("input.txt");
    std::fs::write(&file, &input).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .args([
            "compress",
            "--input",
            file.to_str().unwrap(),
            "--store",
            db.to_str().unwrap(),
            "--json",
        ])
        .env("HOME", dir.path())
        .env("USERPROFILE", dir.path())
        .env("LM_RESIZER_STATE_DIR", dir.path())
        .output()
        .unwrap();
    assert!(result.status.success());
    let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["output"], input);
    assert_eq!(value["cache_keys"], serde_json::json!([]));
}

#[test]
fn tool_output_keeps_raw_when_raw_archive_fails() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".flotte/qa");
    std::fs::create_dir_all(&root).unwrap();
    let dir = tempfile::tempdir_in(root).unwrap();
    let db = dir.path().join("ccr.sqlite");
    let conn = rusqlite::Connection::open(&db).unwrap();
    conn.execute_batch("CREATE TABLE ccr_entries (hash TEXT PRIMARY KEY, original BLOB NOT NULL, created_at INTEGER NOT NULL, ttl_seconds INTEGER NOT NULL); CREATE TRIGGER reject_insert BEFORE INSERT ON ccr_entries BEGIN SELECT RAISE(FAIL, 'synthetic failure'); END;").unwrap();
    drop(conn);
    let input = (0..500)
        .map(|n| format!("INFO événement {n} C:\\projet été\\résumé.txt\r\n"))
        .collect::<String>()
        + "ERROR sentinel\r\n";
    let file = dir.path().join("input.txt");
    std::fs::write(&file, &input).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .args([
            "tool-output",
            "--command",
            "journalctl",
            "--input",
            file.to_str().unwrap(),
            "--store",
            db.to_str().unwrap(),
            "--json",
        ])
        .env("HOME", dir.path())
        .env("USERPROFILE", dir.path())
        .env("LM_RESIZER_STATE_DIR", dir.path())
        .output()
        .unwrap();
    assert!(result.status.success());
    let value: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["output"], input);
    assert_eq!(value["cache_keys"], serde_json::json!([]));
}
