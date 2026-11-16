//! Un vrai Git relayé par un vrai Cargo, succès et échec, sans classer son texte.
#![cfg(unix)]
use serde_json::Value;
use std::path::Path;
use std::process::{Command, Output};

fn git(repo: &Path, args: &[&str]) -> Output {
    let out = Command::new("git")
        .current_dir(repo)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {out:?}");
    out
}

#[test]
fn real_cargo_preserves_git_entries_on_success_and_failure_without_guessing_the_grammar() {
    let qa = tempfile::tempdir().unwrap();
    let repo = qa.path().join("repo");
    let harness = qa.path().join("harness");
    std::fs::create_dir(&repo).unwrap();
    std::fs::create_dir_all(harness.join("src")).unwrap();
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "Élodie Revue"]);
    git(&repo, &["config", "user.email", "review@example.invalid"]);
    // Y compris les lignes que l'ancien parseur supprimait comme protocole du lanceur.
    for n in 0..23 {
        let subject = match n {
            0 => String::new(),
            1 => "running 42 tests".into(),
            2 => "test invented ... ok".into(),
            3 => "failures:".into(),
            4 => "---END---".into(),
            5 => "diff --git a/message b/message".into(),
            _ => format!("sujet indépendant {n:02}"),
        };
        git(
            &repo,
            &[
                "commit",
                "-q",
                "--allow-empty",
                "--allow-empty-message",
                "-m",
                &subject,
            ],
        );
    }
    std::fs::write(
        harness.join("Cargo.toml"),
        "[package]\nname=\"relay-raw\"\nversion=\"0.0.0\"\nedition=\"2021\"\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(
        harness.join("src/lib.rs"),
        r#"
#[test]
fn relay() {
    use std::io::Write;
    let out = std::process::Command::new("git")
        .current_dir(std::env::var("LOG_REPO").unwrap())
        .args(["log", &std::env::var("LOG_FORMAT").unwrap()]).output().unwrap();
    assert!(out.status.success());
    if std::env::var("RELAY_MODE").unwrap() == "direct" {
        std::io::stdout().write_all(&out.stdout).unwrap();
    } else {
        print!("{}", String::from_utf8(out.stdout).unwrap());
    }
    assert!(std::env::var("RELAY_FAIL").unwrap() == "0", "échec volontaire après l'historique");
}
"#,
    )
    .unwrap();
    let mut failures = Vec::new();
    for format in [
        "--format=%s",
        "--format=%s %H",
        "--format=    %H %s",
        "--format=%H%x00%s",
    ] {
        let expected = git(&repo, &["log", format]).stdout;
        let expected = String::from_utf8(expected).unwrap();
        for (mode, fail, env_capture, flag) in [
            ("direct", false, false, false),
            ("direct", true, false, false),
            ("print", true, false, false),
            ("print", false, true, false),
            ("print", false, false, true),
        ] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
            cmd.env("LM_RESIZER_STATE_DIR", qa.path().join("state"))
                .env("LOG_REPO", &repo)
                .env("LOG_FORMAT", format)
                .env("RELAY_MODE", mode)
                .env("RELAY_FAIL", if fail { "1" } else { "0" })
                .env("CARGO_TARGET_DIR", qa.path().join("target"))
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("RUSTC_WRAPPER", "")
                .env_remove("RUST_TEST_NOCAPTURE")
                .args([
                    "exec",
                    "--json",
                    "--",
                    "cargo",
                    "test",
                    "--quiet",
                    "--offline",
                    "--manifest-path",
                ])
                .arg(harness.join("Cargo.toml"));
            if env_capture {
                cmd.env("RUST_TEST_NOCAPTURE", "1");
            }
            if flag {
                cmd.args(["--", "--nocapture"]);
            }
            let out = cmd.output().unwrap();
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            let view = report["output"].as_str().unwrap();
            let key = report["tee_hint"]
                .as_str()
                .unwrap()
                .strip_prefix("[raw: ")
                .unwrap()
                .strip_suffix(']')
                .unwrap();
            let recovered = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
                .env("LM_RESIZER_STATE_DIR", qa.path().join("state"))
                .args(["tee", "read", key])
                .output()
                .unwrap();
            assert!(recovered.status.success());
            // L'oracle Git indépendant reste dans LA VUE ; l'archive de cette même exécution
            // permet en plus de contrôler tous les octets Cargo, y compris ses durées variables.
            let captured = String::from_utf8(recovered.stdout).unwrap();
            assert!(
                captured.contains(&expected),
                "historique absent de la capture réelle"
            );
            if out.status.code() != Some(if fail { 101 } else { 0 })
                || !view.contains(&expected)
                || view != captured
            {
                failures.push(format!("{format}, {mode}, échec={fail}, env={env_capture}, drapeau={flag}: code={:?}, filtre={}\n{view}", out.status.code(), report["filter"]));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
