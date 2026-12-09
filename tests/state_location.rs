//! Emplacement du dossier d'état par défaut (essai réel du 23/11/2026, constats G1 et G7).
//!
//! G1 : l'ancien défaut `~/lm-resizer` est aussi le dossier que crée `git clone` lancé depuis
//! HOME. L'état s'écrivait dans le clone, et la désinstallation du README l'effaçait.
//! G7 : une variable `LM_RESIZER_STATE_DIR` vide valait `PathBuf::from("")`, soit le dossier
//! courant, même pour une commande de lecture comme `stats`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Fichiers et dossiers que lm-resizer écrit dans son dossier d'état.
const STATE_ENTRIES: [&str; 4] = [
    "ccr.sqlite3",
    "exec-history.jsonl",
    "tee",
    "hook-audit.jsonl",
];

/// Lance le binaire avec un HOME jetable et sans aucune variable qui choisit l'état.
fn cli(home: &Path, cwd: &Path, extra_env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    command
        .args(args)
        .current_dir(cwd)
        .env("HOME", home)
        .env("USERPROFILE", home);
    for name in [
        "LM_RESIZER_STATE_DIR",
        "LM_RESIZER_STORE",
        "XDG_STATE_HOME",
        "LOCALAPPDATA",
        "LM_RESIZER_TEE",
        "LM_RESIZER_TRACKING",
    ] {
        command.env_remove(name);
    }
    for (name, value) in extra_env {
        command.env(name, value);
    }
    let output = command.output().unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn state_directory(home: &Path, cwd: &Path, extra_env: &[(&str, &str)]) -> PathBuf {
    let output = cli(home, cwd, extra_env, &["config"]);
    let config: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    PathBuf::from(config["state_directory"].as_str().unwrap())
}

fn state_entries_in(dir: &Path) -> Vec<&'static str> {
    STATE_ENTRIES
        .into_iter()
        .filter(|name| dir.join(name).symlink_metadata().is_ok())
        .collect()
}

fn exec_once(home: &Path, cwd: &Path, extra_env: &[(&str, &str)]) {
    let binary = env!("CARGO_BIN_EXE_lm-resizer");
    cli(home, cwd, extra_env, &["exec", "--", binary, "--version"]);
}

/// Critère 2 du lot : un `git clone` dans `~/lm-resizer`, puis `exec`, ne laisse aucun fichier
/// d'état dans le clone.
#[test]
fn a_clone_in_home_lm_resizer_receives_no_state() {
    let home = tempfile::tempdir().unwrap();
    let clone = home.path().join("lm-resizer");
    std::fs::create_dir_all(clone.join(".git")).unwrap();
    std::fs::write(
        clone.join("Cargo.toml"),
        "[package]\nname = \"lm-resizer\"\n",
    )
    .unwrap();

    exec_once(home.path(), home.path(), &[]);

    assert_eq!(
        state_entries_in(&clone),
        Vec::<&str>::new(),
        "état écrit dans le clone"
    );
    let state = state_directory(home.path(), home.path(), &[]);
    assert_ne!(state, clone);
    assert!(
        !state_entries_in(&state).is_empty(),
        "aucun état écrit dans {}",
        state.display()
    );
}

/// Un HOME vierge reçoit l'état dans `~/.local/state/lm-resizer` (XDG), plus dans `~/lm-resizer`.
#[test]
fn a_fresh_home_uses_the_xdg_state_directory() {
    let home = tempfile::tempdir().unwrap();
    let expected = home.path().join(".local").join("state").join("lm-resizer");
    assert_eq!(state_directory(home.path(), home.path(), &[]), expected);

    exec_once(home.path(), home.path(), &[]);

    assert!(
        !home.path().join("lm-resizer").exists(),
        "ancien dossier recréé"
    );
    assert!(!state_entries_in(&expected).is_empty());
}

/// Continuité : un `~/lm-resizer` qui contient déjà l'état d'une version antérieure, et qui n'est
/// pas un dépôt, reste le dossier d'état (rien n'est déplacé ni perdu).
#[test]
fn an_existing_legacy_state_directory_keeps_being_used() {
    let home = tempfile::tempdir().unwrap();
    let legacy = home.path().join("lm-resizer");
    std::fs::create_dir_all(&legacy).unwrap();
    std::fs::write(
        legacy.join("exec-history.jsonl"),
        r#"{"command":"git log","filter":"git_log","original_bytes":200,"compressed_bytes":80,"bytes_saved":120}
"#,
    )
    .unwrap();

    assert_eq!(state_directory(home.path(), home.path(), &[]), legacy);
    let output = cli(home.path(), home.path(), &[], &["stats", "--json"]);
    let stats: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(stats["exec_history"]["commands"], 1, "{stats}");
}

#[test]
fn a_legacy_candidate_with_only_unrelated_entries_is_left_alone() {
    let home = tempfile::tempdir().unwrap();
    let legacy = home.path().join("lm-resizer");
    let tee = legacy.join("tee");
    std::fs::create_dir_all(&tee).unwrap();
    std::fs::write(legacy.join("notes.txt"), "personal notes").unwrap();
    std::fs::write(tee.join("notice.txt"), "personal notice").unwrap();
    std::fs::write(tee.join("application.log"), "other tool output").unwrap();
    std::fs::create_dir(legacy.join("exec-history.jsonl")).unwrap();

    exec_once(home.path(), home.path(), &[]);

    assert_eq!(
        state_directory(home.path(), home.path(), &[]),
        home.path().join(".local").join("state").join("lm-resizer")
    );
    assert!(!legacy.join("ccr.sqlite3").exists());
    assert_eq!(std::fs::read_dir(&tee).unwrap().count(), 2);
    assert_eq!(
        std::fs::read_to_string(legacy.join("notes.txt")).unwrap(),
        "personal notes"
    );
}

#[test]
fn a_legacy_directory_with_only_a_tee_archive_is_still_recognized() {
    let home = tempfile::tempdir().unwrap();
    let legacy = home.path().join("lm-resizer");
    cli(
        home.path(),
        home.path(),
        &[
            ("LM_RESIZER_STATE_DIR", legacy.to_str().unwrap()),
            ("LM_RESIZER_TRACKING", "0"),
        ],
        &["exec", "--", env!("CARGO_BIN_EXE_lm-resizer"), "--version"],
    );
    // Exec may also initialize the CCR store. Leave only the genuine tee archive.
    for entry in std::fs::read_dir(&legacy).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            std::fs::remove_file(entry.path()).unwrap();
        }
    }
    assert_eq!(state_entries_in(&legacy), ["tee"]);
    assert_eq!(state_directory(home.path(), home.path(), &[]), legacy);
}

#[test]
fn a_legacy_directory_with_only_an_interrupted_capture_is_still_recognized() {
    let home = tempfile::tempdir().unwrap();
    let legacy = home.path().join("lm-resizer");
    let tee = legacy.join("tee");
    std::fs::create_dir_all(&tee).unwrap();
    let name = "partial-1-00000000000000000000000000000000-0000000000000000.log";
    std::fs::write(tee.join(name), b"partial output").unwrap();

    assert_eq!(state_directory(home.path(), home.path(), &[]), legacy);
    let output = cli(home.path(), home.path(), &[], &["tee", "read", name]);
    assert_eq!(output.stdout, b"partial output");
}

#[cfg(unix)]
#[test]
fn config_reports_the_exact_bytes_of_a_non_utf8_state_directory() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    let home = tempfile::tempdir().unwrap();
    let state = home.path().join(OsStr::from_bytes(b"state-\xff"));
    let output = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .arg("config")
        .env("LM_RESIZER_STATE_DIR", &state)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "config: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let config: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(config["state_directory"], state.to_string_lossy().as_ref());
    let exact: Vec<u8> = serde_json::from_value(config["state_directory_bytes"].clone()).unwrap();
    assert_eq!(exact, state.as_os_str().as_bytes());
}

/// Critère 3 du lot : `LM_RESIZER_STATE_DIR=` (vide) ne vaut pas le dossier courant.
#[test]
fn an_empty_state_variable_writes_nothing_in_the_current_directory() {
    let home = tempfile::tempdir().unwrap();
    let work = home.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let empty = [("LM_RESIZER_STATE_DIR", ""), ("LM_RESIZER_STORE", "")];

    cli(home.path(), &work, &empty, &["stats", "--json"]);
    exec_once(home.path(), &work, &empty);

    let left: Vec<_> = std::fs::read_dir(&work)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "écrit dans le dossier courant : {left:?}");
    assert_eq!(
        state_directory(home.path(), &work, &empty),
        home.path().join(".local").join("state").join("lm-resizer")
    );
}

/// Un `XDG_STATE_HOME` vide ou relatif est ignoré, comme le demande la spécification XDG.
#[test]
fn an_empty_or_relative_xdg_state_home_is_ignored() {
    let home = tempfile::tempdir().unwrap();
    let work = home.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let expected = home.path().join(".local").join("state").join("lm-resizer");
    for value in ["", "relatif"] {
        let env = [("XDG_STATE_HOME", value)];
        assert_eq!(
            state_directory(home.path(), &work, &env),
            expected,
            "{value:?}"
        );
        exec_once(home.path(), &work, &env);
    }
    let left: Vec<_> = std::fs::read_dir(&work)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(left.is_empty(), "écrit dans le dossier courant : {left:?}");
}

/// Un `XDG_STATE_HOME` absolu reste respecté.
#[test]
fn an_absolute_xdg_state_home_is_respected() {
    let home = tempfile::tempdir().unwrap();
    let xdg = home.path().join("xdg-state");
    let env = [("XDG_STATE_HOME", xdg.to_str().unwrap())];
    assert_eq!(
        state_directory(home.path(), home.path(), &env),
        xdg.join("lm-resizer")
    );
}
