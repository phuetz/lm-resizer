use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn tee_state(contents: &[u8]) -> tempfile::TempDir {
    let state = tempfile::tempdir().unwrap();
    let tee = state.path().join("tee");
    fs::create_dir(&tee).unwrap();
    fs::write(tee.join("c003fixture.log"), contents).unwrap();
    state
}

fn tee_cli(state: &Path) -> Command {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    cli.env("LM_RESIZER_STATE_DIR", state);
    cli
}

fn tee_read(state: &Path, args: &[&str]) -> Output {
    tee_cli(state)
        .args(["tee", "read", "c003fixture"])
        .args(args)
        .output()
        .unwrap()
}

fn assert_output(output: Output, bytes: &[u8]) {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    assert_eq!(output.stdout, bytes);
}

fn assert_error(output: Output, code: i32, message: &str) {
    assert_eq!(output.status.code(), Some(code), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains(message), "{stderr}");
}

#[test]
fn tee_line_range_is_inclusive_and_keeps_raw_bytes() {
    let contents = b"first\r\n\xff\nlast";
    let state = tee_state(contents);

    assert_output(tee_read(state.path(), &[]), contents);
    assert_output(
        tee_read(state.path(), &["--lines", "1:2"]),
        b"first\r\n\xff\n",
    );
    assert_output(tee_read(state.path(), &["--lignes", "3:3"]), b"last");
}

#[test]
fn tee_regex_keeps_line_endings_and_merges_context() {
    let contents = b"before\nmatch caf\xc3\xa9\r\n\xff\nmatch th\xc3\xa9\r\nafter";
    let state = tee_state(contents);
    let pattern = "^match (café|thé)$";

    assert_output(
        tee_read(state.path(), &["--motif", pattern]),
        b"match caf\xc3\xa9\r\nmatch th\xc3\xa9\r\n",
    );
    assert_output(
        tee_read(state.path(), &["--pattern", pattern, "--context", "1"]),
        contents,
    );
    assert_output(
        tee_read(state.path(), &["--pattern", r"^(?-u:\xFF)$"]),
        b"\xff\n",
    );
}

#[test]
fn tee_context_excludes_distant_lines() {
    let state = tee_state(
        b"omit start\nbefore\nmatch one\nshared\nmatch two\nafter\nomit middle\nleading\nmatch three\ntrailing\nomit end\n",
    );

    assert_output(
        tee_read(state.path(), &["--pattern", "^match ", "--context", "1"]),
        b"before\nmatch one\nshared\nmatch two\nafter\nleading\nmatch three\ntrailing\n",
    );
}

#[test]
fn tee_context_conflicts_with_a_line_range() {
    let state = tee_state(b"first\nsecond\n");

    for args in [
        ["--lines", "1:1", "--context", "1"],
        ["--lignes", "1:1", "--contexte", "0"],
    ] {
        assert_error(tee_read(state.path(), &args), 2, "cannot be used with");
    }
}

#[test]
fn tee_regex_accepts_leading_hyphens() {
    let state = tee_state(b"summary\n  --> src/main.rs:1:1\n---- nom_du_test\n-> note\n");

    assert_output(
        tee_read(state.path(), &["--pattern", "-->"]),
        b"  --> src/main.rs:1:1\n",
    );
    assert_output(
        tee_read(state.path(), &["--motif", "---- nom_du_test"]),
        b"---- nom_du_test\n",
    );
    assert_output(
        tee_read(state.path(), &["--pattern", "-> note"]),
        b"-> note\n",
    );
}

#[test]
fn tee_selection_rejects_bad_arguments_and_reports_empty_results() {
    let state = tee_state(b"first\nsecond\n");

    for range in ["0:1", "2:1", "1:x", "1"] {
        assert_error(
            tee_read(state.path(), &["--lines", range]),
            2,
            "1 <= A <= B",
        );
    }
    for range in ["2:3", "3:4"] {
        assert_error(tee_read(state.path(), &["--lines", range]), 1, "2 lines");
    }
    assert_error(
        tee_read(state.path(), &["--pattern", "^absent$", "--contexte", "1"]),
        1,
        "no lines matched",
    );
    assert_error(
        tee_read(state.path(), &["--pattern", "["]),
        2,
        "unclosed character class",
    );
    assert_error(tee_read(state.path(), &["--context", "0"]), 2, "--pattern");
    assert_error(
        tee_read(state.path(), &["--lines", "1:1", "--pattern", "first"]),
        2,
        "cannot be used with",
    );
}

#[test]
fn successful_tee_reads_count_the_bytes_delivered() {
    let contents = b"before\r\nmatch one\nshared\nmatch two\nafter\nunused";
    let state = tee_state(contents).keep();

    let full = tee_cli(&state)
        .args(["tee", "read", "c003fixture.log"])
        .output()
        .unwrap();
    assert_output(full, contents);
    assert_output(tee_read(&state, &["--lines", "1:1"]), b"before\r\n");
    let matched = b"before\r\nmatch one\nshared\nmatch two\nafter\n";
    assert_output(
        tee_read(&state, &["--pattern", "^match", "--context", "1"]),
        matched,
    );
    assert_error(
        tee_read(&state, &["--pattern", "^absent$"]),
        1,
        "no lines matched",
    );

    let stats = tee_cli(&state).args(["stats", "--json"]).output().unwrap();
    assert!(stats.status.success(), "{stats:?}");
    let report: serde_json::Value = serde_json::from_slice(&stats.stdout).unwrap();
    let feedback = &report["retrieval_feedback"];
    let bytes = contents.len() + b"before\r\n".len() + matched.len();
    assert_eq!(
        feedback,
        &serde_json::json!({
            "retrievals": 3,
            "bytes": bytes,
            "unique_hashes": 1,
            "duplicate_retrievals": 2,
            "by_source": [{"source": "tee", "retrievals": 3, "bytes": bytes}],
        }),
        "successful tee reads must count only delivered bytes, under their canonical archive ID"
    );
}
