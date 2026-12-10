#![cfg(unix)]
use serde_json::{json, Value};
use std::{fs, process::Command};

fn cli(state: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state)
        .env("LM_RESIZER_TRACKING", "1")
        .env("LM_RESIZER_TEE", "1")
        .args(args)
        .output()
        .unwrap()
}
fn stats(state: &std::path::Path) -> Value {
    let out = cli(state, &["stats", "--json"]);
    assert!(out.status.success());
    serde_json::from_slice(&out.stdout).unwrap()
}
fn record(filter: &str, command: &str, original: u64, compressed: u64, saved: u64) -> Value {
    json!({"filter":filter,"command":command,"original_bytes":original,"compressed_bytes":compressed,"bytes_saved":saved})
}
fn write_records(state: &std::path::Path, records: &[Value]) {
    fs::write(
        state.join("exec-history.jsonl"),
        records
            .iter()
            .map(Value::to_string)
            .collect::<Vec<_>>()
            .join("\n")
            + "\n",
    )
    .unwrap();
}

#[test]
fn stats_group_git_log_by_subcommand() {
    let state = tempfile::tempdir().unwrap().keep();
    let repo_path = state.join("depot fictif");
    fs::create_dir(&repo_path).unwrap();
    let legacy = [
        "git --no-pager log -1",
        "git -C depot -c core.quotepath=false log -1",
        "nice -n 10 git --git-dir=.git log -1",
    ]
    .map(|command| record("native:git-log", command, 40, 40, 0));
    write_records(&state, &legacy);

    let git_args = [
        "-C",
        repo_path.to_str().unwrap(),
        "-c",
        "core.pager=programme fictif",
        "--git-dir",
        ".git",
        "log",
        "-h",
    ];
    // Git versions differ on the exit status for `log -h`; the wrapper must
    // preserve the status returned by the Git executable on this machine.
    let direct = Command::new("git").args(git_args).output().unwrap();
    let direct_code = direct.status.code().expect("git terminated by signal");
    let mut args = vec!["exec", "--", "git"];
    args.extend_from_slice(&git_args);
    let output = cli(&state, &args);
    assert_eq!(output.status.code(), Some(direct_code), "{output:?}");
    let report = stats(&state);
    let groups: Vec<_> = report["exec_history"]["by_command"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| (&row["name"], &row["commands"]))
        .collect();
    assert_eq!(
        groups,
        vec![(&json!("git log"), &json!(4))],
        "Git global options must not split the git log bucket"
    );
}

#[test]
fn historical_mixed_filters_use_net_savings() {
    let state = tempfile::tempdir().unwrap();
    // Les rapports ne contiennent que des agrégats par commande. Répartition
    // synthétique : une entrée porte le total du groupe, les autres sont nulles.
    let mut records = Vec::new();
    for (filter, command, count, before, after, saved, tokens_before, tokens_after) in [
        ("native:curl", "curl -L", 2, 446, 139, 307, 182, 52),
        ("lossless:generic", "python3 -u", 3, 3587, 3624, 0, 977, 989),
        (
            "lossless:generic",
            "python3 capture.py",
            4,
            10994,
            11105,
            0,
            3306,
            3342,
        ),
        (
            "lossless:generic",
            "python3 verify.py",
            1,
            389,
            389,
            0,
            139,
            139,
        ),
    ] {
        let mut first = record(filter, command, before, after, saved);
        first["tokenizer"] = json!("tiktoken-rs/o200k_base");
        first["token_count_method"] = json!("exact");
        first["original_tokens"] = json!(tokens_before);
        first["compressed_tokens"] = json!(tokens_after);
        records.push(first);
        for _ in 1..count {
            let mut zero = record(filter, command, 0, 0, 0);
            zero["tokenizer"] = json!("tiktoken-rs/o200k_base");
            zero["token_count_method"] = json!("exact");
            zero["original_tokens"] = json!(0);
            zero["compressed_tokens"] = json!(0);
            records.push(zero);
        }
    }
    write_records(state.path(), &records);
    let s = stats(state.path());
    assert_eq!(s["exec_history"]["commands"], 10);
    assert_eq!(s["exec_history"]["tokens_saved"], 82);
    assert_eq!(s["exec_history"]["bytes_saved"], 159);
    assert_eq!(s["exec_history"]["by_filter"][1]["bytes_saved"], -148);
}
#[test]
fn historical_negative_group_is_signed() {
    let state = tempfile::tempdir().unwrap();
    write_records(
        state.path(),
        &[record("lossless:generic", "python3 -u", 3587, 3624, 0)],
    );
    assert_eq!(stats(state.path())["exec_history"]["bytes_saved"], -37);
}
#[test]
fn empty_store_does_not_hide_execution_activity() {
    let state = tempfile::tempdir().unwrap();
    write_records(state.path(), &[record("generic", "cmd", 1, 1, 0)]);
    let s = stats(state.path());
    assert_eq!(s["empty"], true);
    assert_eq!(s["entries_scope"], "ccr_store");
    assert_eq!(s["has_activity"], true);
}
#[test]
fn larger_generic_view_returns_original_and_counts_passthrough() {
    let state = tempfile::tempdir().unwrap();
    let raw = "out\n\n[stderr]\nerr\n";
    let out = cli(
        state.path(),
        &[
            "exec",
            "--raw-on-failure",
            "--json",
            "--",
            "sh",
            "-c",
            "echo out; echo err >&2",
        ],
    );
    assert!(out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["output"], raw);
    assert_eq!(report["compressed_bytes"], raw.len());
    assert_eq!(report["bytes_saved"], 0);
    assert_eq!(stats(state.path())["exec_history"]["passthrough_larger"], 1);
}

#[test]
fn historical_mobile_aggregate_is_signed() {
    let state = tempfile::tempdir().unwrap();
    let mut records = Vec::new();
    for (command, count, before, after, t_before, t_after) in [
        ("./run-states.sh", 1, 1233, 1233, 489, 489),
        ("./run-touch.sh", 2, 4178, 4215, 1061, 1073),
        ("./run.sh", 2, 2891, 2891, 938, 938),
        ("code-explorer analyze", 1, 1084, 1084, 309, 309),
    ] {
        for i in 0..count {
            let mut item = record(
                "lossless:generic",
                command,
                if i == 0 { before } else { 0 },
                if i == 0 { after } else { 0 },
                0,
            );
            item["tokenizer"] = json!("tiktoken-rs/o200k_base");
            item["token_count_method"] = json!("exact");
            item["original_tokens"] = json!(if i == 0 { t_before } else { 0 });
            item["compressed_tokens"] = json!(if i == 0 { t_after } else { 0 });
            records.push(item);
        }
    }
    write_records(state.path(), &records);
    let h = &stats(state.path())["exec_history"];
    assert_eq!(h["commands"], 6);
    assert_eq!(h["tokens_saved"], -12);
    assert_eq!(h["original_bytes"], 9386);
    assert_eq!(h["compressed_bytes"], 9423);
    assert_eq!(h["bytes_saved"], -37);
}

#[test]
fn failed_exec_returns_original_and_preserves_status_in_both_paths() {
    for flags in [&["--json"][..], &["--raw-on-failure", "--json"][..]] {
        let state = tempfile::tempdir().unwrap();
        let mut args = vec!["exec"];
        args.extend_from_slice(flags);
        args.extend_from_slice(&["--", "sh", "-c", "echo out; echo err >&2; exit 3"]);
        let out = cli(state.path(), &args);
        assert_eq!(out.status.code(), Some(3));
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let expected = if flags.len() == 1 {
            "out\nerr\n"
        } else {
            "out\n\n[stderr]\nerr\n"
        };
        assert_eq!(report["output"], expected);
        assert_eq!(report["original_bytes"], report["compressed_bytes"]);
        assert_eq!(report["bytes_saved"], 0);
        assert!(report["compression_steps"]
            .as_array()
            .unwrap()
            .contains(&json!("passthrough_larger")));
        let history = std::fs::read_to_string(state.path().join("exec-history.jsonl")).unwrap();
        let row: Value = serde_json::from_str(history.trim()).unwrap();
        assert_eq!(row["bytes_saved"], 0);
        assert_eq!(row["passthrough_larger"], true);
        assert_eq!(stats(state.path())["exec_history"]["passthrough_larger"], 1);
    }
}

#[test]
fn tool_output_individual_and_history_bytes_saved_can_be_negative() {
    let state = tempfile::tempdir().unwrap();
    let input = state.path().join("input");
    fs::write(&input, "oops\n").unwrap();
    let out = cli(
        state.path(),
        &[
            "tool-output",
            "--json",
            "--command",
            "unknown",
            "--exit-code",
            "3",
            "--input",
            input.to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(3));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let delta =
        report["original_bytes"].as_i64().unwrap() - report["compressed_bytes"].as_i64().unwrap();
    assert!(delta < 0);
    assert_eq!(report["bytes_saved"], delta);
    let history = fs::read_to_string(state.path().join("exec-history.jsonl")).unwrap();
    let row: Value = serde_json::from_str(history.trim()).unwrap();
    assert_eq!(row["bytes_saved"], delta);
    assert_eq!(stats(state.path())["exec_history"]["bytes_saved"], delta);
}

#[test]
fn streamed_passthrough_does_not_repeat_the_original() {
    let state = tempfile::tempdir().unwrap();
    let out = cli(
        state.path(),
        &[
            "exec",
            "--stream",
            "--",
            "sh",
            "-c",
            "printf out; printf err >&2; exit 3",
        ],
    );
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(out.stdout, b"out");
    assert_eq!(out.stderr, b"err");
    assert_eq!(stats(state.path())["exec_history"]["passthrough_larger"], 1);
}

#[test]
fn non_utf8_exec_reports_signed_expansion_and_archives_exact_bytes() {
    let state = tempfile::tempdir().unwrap();
    let out = cli(
        state.path(),
        &["exec", "--json", "--", "sh", "-c", "printf '\\377'"],
    );
    assert!(out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    let delta =
        report["original_bytes"].as_i64().unwrap() - report["compressed_bytes"].as_i64().unwrap();
    assert!(delta < 0);
    assert_eq!(report["bytes_saved"], delta);
    let history = fs::read_to_string(state.path().join("exec-history.jsonl")).unwrap();
    let row: Value = serde_json::from_str(history.trim()).unwrap();
    assert_eq!(row["bytes_saved"], delta);
    let hint = report["tee_hint"].as_str().unwrap();
    let id = hint
        .strip_prefix("[raw: ")
        .unwrap()
        .strip_suffix(']')
        .unwrap();
    assert_eq!(cli(state.path(), &["tee", "read", id]).stdout, [0xff]);
}
