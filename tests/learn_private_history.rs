//! `learn --write` ne recopie pas l'historique privé d'exécution dans le projet (audit de
//! sécurité du 21/10/2026, C4). Avant : `by_command` (deux premiers mots de chaque commande, tous
//! projets confondus) partait dans `.lm-resizer/learning/recommendations.json`, écrit selon le
//! umask (0644) ; un `env DB_URL=postgres://u:secret@…` lancé ailleurs y apparaissait en clair.
#![cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

const MARKER: &str = "sk-DUMMY-LEARN-0007";

fn lm(state: &Path, cwd: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    command
        .current_dir(cwd)
        .env("LM_RESIZER_STATE_DIR", state)
        .env_remove("LM_RESIZER_STORE")
        .env("LM_RESIZER_TRACKING", "1");
    command
}

#[test]
fn learn_write_keeps_command_text_out_of_the_project() {
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let (project_a, project_b) = (dir.path().join("projA"), dir.path().join("projB"));
    std::fs::create_dir_all(&project_a).unwrap();
    std::fs::create_dir_all(&project_b).unwrap();

    let secret = format!("DUMMY_DB_URL=postgres://u:{MARKER}@db/x");
    let out = lm(&state, &project_a)
        .args(["exec", "--", "env", &secret, "true"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let history = std::fs::read_to_string(state.join("exec-history.jsonl")).unwrap();
    assert!(
        history.contains(MARKER),
        "l'historique n'a pas la commande : {history}"
    );

    let sessions = dir.path().join("empty.jsonl");
    std::fs::write(&sessions, "").unwrap();
    let out = lm(&state, &project_b)
        .arg("learn")
        .arg(&sessions)
        .arg("--write")
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");

    let learning = project_b.join(".lm-resizer").join("learning");
    for name in ["recommendations.json", "AGENT_RECOMMENDATIONS.md"] {
        let path = learning.join(name);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            !text.contains(MARKER),
            "{name} recopie l'historique :\n{text}"
        );
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode & 0o077, 0, "{name} a le mode {mode:o}");
    }
    let memory: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(learning.join("recommendations.json")).unwrap(),
    )
    .unwrap();
    assert!(
        memory["exec_history"].get("by_command").is_none(),
        "{memory}"
    );
    // Les agrégats par filtre, seuls utilisés par le Markdown, restent.
    assert!(memory["exec_history"]["by_filter"].is_array(), "{memory}");
}
