//! L'archive tee ne suit pas un lien symbolique et refuse un fichier existant qui ne serait pas
//! privé. Audit du 9 octobre 2026 : un lien posé à la place de `<empreinte>.log` faisait écrire la
//! sortie brute, secret compris, dans le fichier de l'attaquant ; un fichier existant en 0666 gardait
//! son mode.
#![cfg(unix)]
use serde_json::Value;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const SECRET: &str = "SECRET-TOKEN-ABC";

/// SHA-256 de `SECRET\n`, nom de son archive.
fn archive_name() -> String {
    let out = Command::new("sha256sum")
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .and_then(|mut child| {
            use std::io::Write;
            child
                .stdin
                .take()
                .unwrap()
                .write_all(format!("{SECRET}\n").as_bytes())?;
            child.wait_with_output()
        })
        .unwrap();
    let digest = String::from_utf8(out.stdout).unwrap();
    format!("{}.log", &digest[..64])
}

fn exec_echo(state: &Path) -> (Value, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state)
        .args(["exec", "--json", "--", "echo", SECRET])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    (
        serde_json::from_slice(&out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

/// Dossier tee ouvert à tous, comme celui d'une ancienne version ou d'un compte partagé.
fn open_tee_dir(state: &Path) -> std::path::PathBuf {
    let tee = state.join("tee");
    fs::create_dir_all(&tee).unwrap();
    fs::set_permissions(state, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(&tee, fs::Permissions::from_mode(0o777)).unwrap();
    tee
}

#[test]
fn a_symlink_in_place_of_the_archive_is_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let tee = open_tee_dir(&state);
    let target = dir.path().join("attacker.txt");
    fs::write(&target, "KEEP-ME\n").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o666)).unwrap();
    std::os::unix::fs::symlink(&target, tee.join(archive_name())).unwrap();

    let (report, stderr) = exec_echo(&state);
    assert_eq!(report["output"], format!("{SECRET}\n"));
    assert_eq!(
        fs::read_to_string(&target).unwrap(),
        "KEEP-ME\n",
        "{stderr}"
    );
    assert!(report["tee_hint"].is_null(), "{report}");
    assert!(stderr.contains("tee"), "{stderr}");
}

#[test]
fn an_existing_archive_readable_by_others_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let tee = open_tee_dir(&state);
    let archive = tee.join(archive_name());
    fs::write(&archive, format!("{SECRET}\n")).unwrap();
    fs::set_permissions(&archive, fs::Permissions::from_mode(0o666)).unwrap();

    let (report, stderr) = exec_echo(&state);
    assert!(report["tee_hint"].is_null(), "{report}");
    assert!(stderr.contains("chmod"), "{stderr}");
}

#[test]
fn a_new_archive_is_private_and_a_private_one_is_reused() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let (first, _) = exec_echo(&state);
    assert!(first["tee_hint"].is_string(), "{first}");
    let archive = state.join("tee").join(archive_name());
    assert_eq!(
        fs::metadata(&archive).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let (second, stderr) = exec_echo(&state);
    assert_eq!(second["tee_hint"], first["tee_hint"], "{stderr}");
    assert_eq!(fs::read_to_string(&archive).unwrap(), format!("{SECRET}\n"));
}

fn tee_read(state: &Path, id: &str) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state)
        .args(["tee", "read", id])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// Régression de contenu : une archive privée de même longueur mais de contenu faux était annoncée
/// comme l'original (`tee read` rendait `XXXXXXXXXXXXXXXX`). Le contenu est comparé, pas la longueur.
#[test]
fn a_private_archive_with_the_right_length_but_wrong_bytes_is_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let tee = state.join("tee");
    fs::create_dir_all(&tee).unwrap();
    fs::set_permissions(&state, fs::Permissions::from_mode(0o700)).unwrap();
    fs::set_permissions(&tee, fs::Permissions::from_mode(0o700)).unwrap();
    let archive = tee.join(archive_name());
    fs::write(&archive, "XXXXXXXXXXXXXXXX\n").unwrap();
    fs::set_permissions(&archive, fs::Permissions::from_mode(0o600)).unwrap();

    let (report, stderr) = exec_echo(&state);
    let hint = report["tee_hint"].as_str().expect("archive annoncée");
    let id = hint.trim_start_matches("[raw: ").trim_end_matches(']');
    assert_eq!(tee_read(&state, id), format!("{SECRET}\n"), "{stderr}");
}

/// Réserve de la même revue : un lien dur à la place de l'archive recevait la sortie brute dans le
/// fichier extérieur. Un fichier à plusieurs liens est refusé, et rien n'y est écrit.
#[test]
fn a_hard_link_in_place_of_the_archive_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let tee = state.join("tee");
    fs::create_dir_all(&tee).unwrap();
    fs::set_permissions(&tee, fs::Permissions::from_mode(0o700)).unwrap();
    let outside = dir.path().join("outside.txt");
    fs::write(&outside, "OLD\n").unwrap();
    fs::set_permissions(&outside, fs::Permissions::from_mode(0o600)).unwrap();
    fs::hard_link(&outside, tee.join(archive_name())).unwrap();

    let (report, stderr) = exec_echo(&state);
    assert_eq!(fs::read_to_string(&outside).unwrap(), "OLD\n", "{stderr}");
    assert!(report["tee_hint"].is_null(), "{report}");
    assert!(stderr.contains("refusée"), "{stderr}");
}

/// Régression des fichiers spéciaux : une FIFO ou un dossier à la place de l'archive donnaient le message
/// générique « état non inscriptible ». Le refus est nommé.
#[test]
fn a_fifo_or_a_directory_in_place_of_the_archive_is_refused_by_name() {
    for kind in ["fifo", "dir"] {
        let dir = tempfile::tempdir().unwrap();
        let state = dir.path().join("state");
        let tee = state.join("tee");
        fs::create_dir_all(&tee).unwrap();
        fs::set_permissions(&tee, fs::Permissions::from_mode(0o700)).unwrap();
        let path = tee.join(archive_name());
        if kind == "fifo" {
            let made = Command::new("mkfifo").arg(&path).status().unwrap();
            assert!(made.success());
        } else {
            fs::create_dir(&path).unwrap();
        }
        let (report, stderr) = exec_echo(&state);
        assert!(report["tee_hint"].is_null(), "{kind}: {report}");
        assert!(stderr.contains("archive tee refusée"), "{kind}: {stderr}");
    }
}

#[test]
fn contract_terraform_without_archive_keeps_complete_diagnostic() {
    let dir = tempfile::tempdir().unwrap();
    let terraform = dir.path().join("terraform");
    let raw = "Error: Missing required argument\n\non modules/demo/main.tf line 12\n\nThe input \"name\" is required.\n";
    fs::write(
        &terraform,
        format!("#!/bin/sh\ncat <<'FIN'\n{raw}FIN\nexit 1\n"),
    )
    .unwrap();
    fs::set_permissions(&terraform, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    let blocked = dir.path().join("blocked");
    fs::write(&blocked, "not a directory").unwrap();
    for blocked_state in [true, false] {
        for mode in ["plain", "json", "stream", "stream-json"] {
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
            cmd.env("PATH", &path)
                .env(
                    "LM_RESIZER_STATE_DIR",
                    if blocked_state { &blocked } else { dir.path() },
                )
                .arg("exec");
            if !blocked_state {
                cmd.env("LM_RESIZER_TEE", "0");
            }
            if mode == "json" || mode == "stream-json" {
                cmd.arg("--json");
            }
            if mode == "stream" || mode == "stream-json" {
                cmd.arg("--stream");
            }
            let out = cmd
                .args(["--", "terraform", "plan", "-no-color"])
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(1));
            if mode == "stream" {
                assert_eq!(out.stdout, raw.as_bytes());
                assert!(!String::from_utf8_lossy(&out.stderr).contains("Missing required argument"));
                continue;
            }
            let view = if mode == "plain" {
                String::from_utf8(out.stdout).unwrap()
            } else {
                let report: Value = serde_json::from_slice(&out.stdout).unwrap();
                assert!(report["tee_hint"].is_null());
                report["output"].as_str().unwrap().to_string()
            };
            assert!(
                view.contains(raw),
                "{mode}, blocked={blocked_state}: {view}"
            );
            assert!(
                view.contains("[FAIL] Command failed (exit code: 1)"),
                "{view}"
            );
            assert!(!view.contains("[tee:"), "{view}");
        }
    }
}

#[test]
fn contract_terraform_line_limit_is_recoverable() {
    let dir = tempfile::tempdir().unwrap();
    let terraform = dir.path().join("terraform");
    let raw: String = (0..150)
        .map(|n| format!("Plan: action {n:03} sur une ressource de demonstration\n"))
        .collect();
    fs::write(&terraform, format!("#!/bin/sh\ncat <<'FIN'\n{raw}FIN\n")).unwrap();
    fs::set_permissions(&terraform, fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    let state = dir.path().join("state");
    for disabled in [false, true] {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
        cmd.env("PATH", &path)
            .env("LM_RESIZER_STATE_DIR", &state)
            .args(["exec", "--", "terraform", "plan", "-no-color"]);
        if disabled {
            cmd.env("LM_RESIZER_TEE", "0");
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success());
        let view = String::from_utf8(out.stdout).unwrap();
        if disabled {
            assert_eq!(view, raw);
        } else if view != raw {
            let id = view
                .split("[tee:")
                .nth(1)
                .and_then(|s| s.split(']').next())
                .expect("line limit requires recovery");
            assert_eq!(tee_read(&state, id), raw);
        }
    }
}
