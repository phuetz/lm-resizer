use std::path::Path;
use std::process::{Command, Output};

fn run(path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .arg("smart")
        .arg(path)
        .args(args)
        .env(
            "LM_RESIZER_STORE",
            path.parent().unwrap().join("store.sqlite"),
        )
        .env(
            "LM_RESIZER_CODE_EXPLORER_BIN",
            "absent-smart-ast-test-producer",
        )
        .env("LM_RESIZER_NO_CODE_EXPLORER", "1")
        .output()
        .unwrap()
}

#[test]
fn legacy_text_and_json_remain_byte_identical_to_baseline() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source.rs");
    std::fs::write(&path, include_bytes!("fixtures/smart/legacy.rs")).unwrap();
    let text = run(&path, &[]);
    assert!(text.status.success());
    assert_eq!(
        text.stdout,
        include_bytes!("fixtures/smart/legacy.expected.txt")
    );
    let json = run(&path, &["--json"]);
    assert!(json.status.success());
    let baseline = include_bytes!("fixtures/smart/legacy.expected.json");
    let mut expected: serde_json::Value = serde_json::from_slice(baseline).unwrap();
    let report: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    // A temporary directory can inherit a Code Explorer index from an ancestor.
    // Check its fallback diagnostic before normalizing only the environment-dependent fields.
    match report["advice"]["status"].as_str() {
        Some("producer-missing") => {}
        Some("advice-stale") => {
            assert_eq!(
                report["advice"]["detail"],
                "Code Explorer index predates file"
            )
        }
        other => panic!("unexpected Code Explorer fallback {other:?}: {report}"),
    }
    for field in ["status", "detail"] {
        expected["advice"][field] = report["advice"][field].clone();
    }
    assert_eq!(
        json.stdout,
        format!("{}\n", serde_json::to_string_pretty(&expected).unwrap()).as_bytes()
    );
    for option in ["--model", "--ultra-compact"] {
        assert!(!run(&path, &[option]).status.success());
    }
}

#[test]
fn ast_json_reports_exact_tokens_and_needs_no_store() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("source.rs");
    let source = include_str!("fixtures/smart/legacy.rs");
    std::fs::write(&path, source).unwrap();
    let output = run(
        &path,
        &["--ast", "--json", "--store", path.to_str().unwrap()],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let summary = report["output"].as_str().unwrap();
    assert!(summary.contains("pub fn total(values: &[u64]) -> u64"));
    assert!(!summary.contains("total +="));
    assert_eq!(report["original_bytes"], source.len());
    assert_eq!(report["compressed_bytes"], summary.len());
    use lm_resizer_core::tokenizer::{TiktokenCounter, Tokenizer};
    let counter = TiktokenCounter::for_model("gpt-4o").unwrap();
    assert_eq!(report["original_tokens"], counter.count_text(source));
    assert_eq!(report["compressed_tokens"], counter.count_text(summary));
    assert_eq!(report["token_count_method"], "exact");
    assert_eq!(report["tokenizer"], "tiktoken-rs/o200k_base");
    assert!(summary.len() < source.len() / 4);
    assert!(!dir.path().join("store.sqlite").exists());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
}
