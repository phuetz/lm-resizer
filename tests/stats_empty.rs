//! Recorded activity remains visible without changing the CCR empty contract.
#![cfg(unix)]

use serde_json::Value;
use std::process::Command;

fn cli(home: &std::path::Path, args: &[&str]) -> std::process::Output {
    let output = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("HOME", home)
        .env("LM_RESIZER_STATE_DIR", home.join("lm-resizer"))
        .env_remove("LM_RESIZER_STORE")
        .env("LM_RESIZER_TRACKING", "1")
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    output
}

#[test]
fn stats_with_exec_history_reports_activity_and_matches_text() {
    let home = tempfile::tempdir().unwrap();
    let fresh: Value =
        serde_json::from_slice(&cli(home.path(), &["stats", "--json"]).stdout).unwrap();
    assert_eq!(fresh["empty"], true);
    assert_eq!(fresh["entries"], 0);
    assert_eq!(fresh["has_activity"], false);
    assert_eq!(fresh["entries_scope"], "ccr_store");

    for text in [
        "premiere commande",
        "deuxieme commande",
        "troisieme commande",
    ] {
        cli(home.path(), &["exec", "--", "printf", text]);
    }
    let stats: Value =
        serde_json::from_slice(&cli(home.path(), &["stats", "--json"]).stdout).unwrap();
    assert_eq!(stats["exec_history"]["commands"], 3);
    assert_eq!(stats["entries"], 0, "short output needs no CCR entry");
    assert_eq!(stats["empty"], true, "empty continues to describe the CCR");
    assert_eq!(stats["has_activity"], true);
    assert_eq!(stats["entries_scope"], "ccr_store");

    let default: Value = serde_json::from_slice(&cli(home.path(), &["stats"]).stdout).unwrap();
    assert_eq!(stats, default);
    let markdown = String::from_utf8(cli(home.path(), &["stats", "--markdown"]).stdout).unwrap();
    for (label, key) in [
        ("Exec commands", "commands"),
        ("Bytes saved", "bytes_saved"),
        ("Tokens saved", "tokens_saved"),
    ] {
        assert!(
            markdown.contains(&format!("- {label}: {}", stats["exec_history"][key])),
            "{markdown}"
        );
    }
    let gain = String::from_utf8(cli(home.path(), &["gain"]).stdout).unwrap();
    for (label, key) in [
        ("Total commands", "commands"),
        ("Original tokens", "original_tokens"),
        ("Output tokens", "compressed_tokens"),
        ("Tokens saved", "tokens_saved"),
    ] {
        assert!(
            gain.contains(&format!("{label}: {}", stats["exec_history"][key])),
            "{gain}"
        );
    }

    let selected: Value = serde_json::from_slice(
        &cli(home.path(), &["stats", "--json", "--history", "--project"]).stdout,
    )
    .unwrap();
    assert_eq!(selected["empty"], true);
    assert_eq!(selected["has_activity"], true);
    assert_eq!(selected["exec_history"]["commands"], 3);
    assert_eq!(selected["history"].as_array().unwrap().len(), 3);

    let other_project = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("HOME", home.path())
        .env("LM_RESIZER_STATE_DIR", home.path().join("lm-resizer"))
        .env_remove("LM_RESIZER_STORE")
        .current_dir(home.path())
        .args(["stats", "--json", "--project"])
        .output()
        .unwrap();
    assert!(other_project.status.success(), "{other_project:?}");
    let other_project: Value = serde_json::from_slice(&other_project.stdout).unwrap();
    assert_eq!(other_project["exec_history"]["commands"], 0);
    assert_eq!(other_project["empty"], true);
    assert_eq!(
        other_project["has_activity"], false,
        "respect the selected project"
    );
}
