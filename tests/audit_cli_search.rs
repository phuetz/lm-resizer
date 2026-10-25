use std::{fs, process::Command};
#[test]
fn clustered_search_compresses_and_retains_real_diagnostics() {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("search.txt");
    let mut raw = (1..=200)
        .map(|n| format!("src/sample.rs:{n}: repeated context for the worker queue\n"))
        .collect::<String>();
    raw.push_str("src/sample.rs:201: ERROR connection reset by peer\n");
    raw = raw.replace(
        "src/sample.rs:117: repeated context for the worker queue",
        "src/sample.rs:117: ERROR unexpected disconnect",
    );
    fs::write(&path, &raw).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
        .args(["compress", "--input"])
        .arg(&path)
        .arg("--json")
        .output()
        .unwrap();
    assert!(out.status.success());
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(report["bytes_saved"].as_u64().unwrap() > 0);
    assert!(report["output"]
        .as_str()
        .unwrap()
        .contains("src/sample.rs:201: ERROR connection reset by peer"));
    assert!(report["output"]
        .as_str()
        .unwrap()
        .contains("src/sample.rs:117: ERROR unexpected disconnect"));
    let key = report["cache_keys"][0].as_str().unwrap();
    let recovered = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
        .args(["retrieve", key])
        .output()
        .unwrap();
    assert!(recovered.status.success());
    assert_eq!(recovered.stdout, raw.as_bytes());
}
