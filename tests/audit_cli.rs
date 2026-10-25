use std::{fs, process::Command};
#[test]
fn smart_ast_reports_exact_tokens() {
    use lm_resizer_core::tokenizer::{TiktokenCounter, Tokenizer};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample.rs");
    let source = "pub fn hello() -> &'static str { \\\"hello\\\" }\n".replace("\\\"", "\"");
    fs::write(&path, &source).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .args(["smart", "--ast", "--json"])
        .arg(&path)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["token_count_method"], "exact");
    let counter = TiktokenCounter::for_model("gpt-4o").unwrap();
    assert_eq!(
        v["original_tokens"].as_u64().unwrap(),
        counter.count_text(&source) as u64
    );
    assert_eq!(
        v["compressed_tokens"].as_u64().unwrap(),
        counter.count_text(v["output"].as_str().unwrap()) as u64
    );
}
#[test]
fn corrupted_png_is_rejected_without_invented_dimensions() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("corrupt.png");
    fs::write(&path, b"\x89PNG\r\n\x1a\nCORRUPTED_PNG_DATA_NOT_AN_IMAGE").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .arg("image")
        .arg(&path)
        .arg("--json")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("invalid"));
}
#[test]
fn file_arguments_accept_positional_and_named_forms() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("input.json");
    fs::write(&path, "{ \"ok\": true }").unwrap();
    for args in [
        vec!["compress", path.to_str().unwrap(), "--json"],
        vec!["compress", "--input", path.to_str().unwrap(), "--json"],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("LM_RESIZER_STATE_DIR", dir.path().join("state"))
            .args(&args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let filter = dir.path().join("filter.toml");
    fs::write(&filter, "").unwrap();
    for args in [
        vec!["trust-filters", filter.to_str().unwrap()],
        vec!["trust-filters", "--path", filter.to_str().unwrap()],
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("LM_RESIZER_STATE_DIR", dir.path().join("state"))
            .args(&args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}
