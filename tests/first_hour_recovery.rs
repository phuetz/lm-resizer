use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
    time::{Duration, UNIX_EPOCH},
};

fn command(state: &std::path::Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    c.env("LM_RESIZER_STATE_DIR", state);
    c
}

#[test]
fn tee_list_sorts_by_modification_date_and_prints_it() {
    let dir = tempfile::tempdir().unwrap();
    let tee = dir.path().join("tee");
    fs::create_dir(&tee).unwrap();
    for (name, secs) in [("z.log", 1_600_000_000), ("a.log", 1_700_000_000)] {
        let f = fs::File::create(tee.join(name)).unwrap();
        f.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
            .unwrap();
    }
    let out = command(dir.path()).args(["tee", "list"]).output().unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<_> = text.lines().collect();
    assert!(
        lines[0].contains("a.log") && lines[0].contains("2023"),
        "{text}"
    );
    assert!(
        lines[1].contains("z.log") && lines[1].contains("2020"),
        "{text}"
    );
}

#[test]
fn missing_tee_suggests_list() {
    let dir = tempfile::tempdir().unwrap();
    let out = command(dir.path())
        .args(["tee", "read", "unknown"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("lm-resizer tee list"));
}

/// `retrieve --list` montre les archives `tee`, pas les clés CCR : le conseil donne la cause
/// (expiration) et l'action utile, sans renvoyer vers une liste qui ne contient pas la clé.
#[test]
fn missing_ccr_explains_expiry_without_pointing_to_tee_as_ccr_list() {
    let dir = tempfile::tempdir().unwrap();
    for key in ["000000000000", "not a key"] {
        let out = command(dir.path())
            .args(["retrieve", key])
            .output()
            .unwrap();
        assert!(!out.status.success());
        let error = String::from_utf8_lossy(&out.stderr);
        assert!(
            error.contains("expire after 30 minutes")
                && error.contains("rerun the call")
                && !error.contains("retrieve --list"),
            "{error}"
        );
    }
}

#[test]
fn binary_compress_explains_alternatives() {
    let dir = tempfile::tempdir().unwrap();
    let mut child = command(dir.path())
        .arg("compress")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(&[0xff]).unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(!out.status.success());
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(
        error.contains("UTF-8")
            && error.contains("lm-resizer exec")
            && error.contains("lm-resizer image"),
        "{error}"
    );
}

#[cfg(unix)]
fn inspect(state: &std::path::Path, mode: &str, script: &str) -> std::process::Output {
    command(state)
        .args([mode, "--", "sh", "-c", script])
        .output()
        .unwrap()
}

#[cfg(unix)]
#[test]
fn unrecognised_failure_output_is_shown_complete_not_as_markers_alone() {
    let dir = tempfile::tempdir().unwrap();
    let lines = "the flux capacitor is misaligned and the warp core is offline\n\
                 please rotate the dilithium crystals before retrying\n";
    let script = format!("printf '{}'; exit 2", lines.replace('\n', "\\n"));
    for mode in ["err", "test"] {
        let out = inspect(dir.path(), mode, &script);
        assert_eq!(out.status.code(), Some(2));
        assert_eq!(
            String::from_utf8(out.stdout).unwrap(),
            format!("[FAIL] Command failed (exit code: 2)\n{lines}")
        );
    }
    let numbers = (1..=12).map(|n| format!("{n}\n")).collect::<String>();
    let out = inspect(dir.path(), "err", "seq 1 12; exit 3");
    assert_eq!(
        String::from_utf8(out.stdout).unwrap(),
        format!("[FAIL] Command failed (exit code: 3)\n{numbers}")
    );
}

/// Une vue `err` qui omet des lignes affiche toujours l'identifiant de l'archive, même sous le
/// seuil de 30 % ; si cette ligne coûte plus que les lignes omises, la sortie complète revient.
#[cfg(unix)]
#[test]
fn omitted_lines_always_come_with_their_recovery_id() {
    let dir = tempfile::tempdir().unwrap();
    let mut views = Vec::new();
    for tail in [1, 3, 6, 10] {
        let script = format!(
            "echo 'error: the widget failed to start'; \
             for i in 1 2 3 4 5 6 7 8 9 10 11 12; do \
             echo \"  detail $i: the widget configuration value was not accepted by the loader\"; done; \
             echo; echo; i=0; while [ $i -lt {tail} ]; do i=$((i+1)); \
             echo \"unrelated tail line $i with several ordinary words\"; done; exit 1"
        );
        let out = command(dir.path())
            .args(["err", "--json", "--", "sh", "-c", &script])
            .output()
            .unwrap();
        let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        let view = report["output"].as_str().unwrap().to_string();
        let id = report["tee_hint"]
            .as_str()
            .unwrap()
            .strip_prefix("[raw: ")
            .unwrap()
            .strip_suffix(']')
            .unwrap()
            .to_string();
        let raw = command(dir.path())
            .args(["tee", "read", &id])
            .output()
            .unwrap()
            .stdout;
        let raw = String::from_utf8(raw).unwrap();
        let original = report["original_tokens"].as_i64().unwrap();
        let shown = report["compressed_tokens"].as_i64().unwrap();
        if view.contains(" lines omitted]") {
            assert!(
                view.ends_with(&format!("[tee:{id}] lm-resizer tee read {id}\n")),
                "tail {tail}: {view}"
            );
            assert!(shown < original, "tail {tail}: {shown} >= {original}");
        } else {
            assert_eq!(
                view,
                format!("[FAIL] Command failed (exit code: 1)\n{raw}"),
                "tail {tail}"
            );
        }
        views.push((tail, view.contains(" lines omitted]"), shown, original));
    }
    // Les deux branches sont exercées : sans cela le test ne prouverait rien.
    assert!(!views[0].1, "{views:?}");
    let reduced = views.iter().find(|v| v.0 == 6).unwrap();
    assert!(reduced.1 && reduced.2 * 10 > reduced.3 * 7, "{views:?}");
}

#[cfg(unix)]
fn inspect_json(state: &std::path::Path, mode: &str, script: &str) -> serde_json::Value {
    let out = command(state)
        .args([mode, "--json", "--", "sh", "-c", script])
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout).unwrap()
}

/// Revue Argon du 31/10, bogue 1A : la bannière `[non-UTF-8 capture: …]` est une note de
/// décodage, pas un diagnostic. Elle ne doit pas « retenir » la première ligne et cacher le reste
/// d'un échec sans mot-clé reconnu derrière `[+N lines omitted]`.
#[cfg(unix)]
#[test]
fn non_utf8_failure_without_diagnostic_is_shown_complete() {
    let dir = tempfile::tempdir().unwrap();
    let script = "printf '\\377ordinary line 1\\n'; i=1; while [ $i -lt 40 ]; do i=$((i+1)); \
                  echo \"ordinary line $i without any keyword\"; done; exit 2";
    for mode in ["err", "test"] {
        let out = inspect(dir.path(), mode, script);
        assert_eq!(out.status.code(), Some(2));
        let view = String::from_utf8(out.stdout).unwrap();
        assert!(!view.contains(" lines omitted]"), "{mode}: {view}");
        assert!(
            view.starts_with("[FAIL] Command failed (exit code: 2)\n[non-UTF-8 capture: "),
            "{mode}: {view}"
        );
        assert!(view.contains("\n\\xFFordinary line 1\n"), "{mode}: {view}");
        for i in 2..=40 {
            assert!(
                view.contains(&format!("\nordinary line {i} without any keyword\n")),
                "{mode}: line {i} missing: {view}"
            );
        }
        // Les octets affichés ne sont pas les octets réels : le rappel reste obligatoire.
        let last = view.lines().last().unwrap();
        assert!(
            last.starts_with("[tee:") && last.contains("lm-resizer tee read "),
            "{mode}: {view}"
        );
    }
}

/// Revue Argon du 31/10, bogue 1B : sur une capture non UTF-8, le rappel obligatoire ne doit pas
/// court-circuiter la règle des omissions (une vue qui omet des lignes coûte moins que le brut,
/// sinon la sortie complète revient).
#[cfg(unix)]
#[test]
fn non_utf8_omissions_never_cost_more_than_the_original() {
    let dir = tempfile::tempdir().unwrap();
    let script = "printf '\\377\\nunrelated line 1\\nunrelated line 2\\nerror: boom\\n'; exit 1";
    for mode in ["err", "test", "summary"] {
        let report = inspect_json(dir.path(), mode, script);
        let view = report["output"].as_str().unwrap();
        let original = report["original_tokens"].as_i64().unwrap();
        let shown = report["compressed_tokens"].as_i64().unwrap();
        if view.contains(" lines omitted]") {
            assert!(shown < original, "{mode}: {shown} >= {original}: {view}");
        } else {
            for line in [
                "\\xFF",
                "unrelated line 1",
                "unrelated line 2",
                "error: boom",
            ] {
                assert!(view.contains(&format!("\n{line}\n")), "{mode}: {view}");
            }
        }
        let last = view.lines().last().unwrap();
        assert!(last.starts_with("[tee:"), "{mode}: {view}");
        assert_eq!(view.matches("[tee:").count(), 1, "{mode}: {view}");
    }
}

/// Revue Argon du 31/10, cas 1C : un texte UTF-8 valide qui commence par les mots de la bannière
/// n'est pas une capture non UTF-8. Il sort inchangé, sans rappel payant.
#[test]
fn utf8_text_resembling_the_non_utf8_banner_is_left_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let text = "[non-UTF-8 capture: literal ascii text]\nhello\n";
    #[cfg(unix)]
    let script = format!("printf '{}'", text.replace('\n', "\\n"));
    let mut cmd = command(dir.path());
    cmd.args(["exec", "--json", "--"]);
    #[cfg(unix)]
    cmd.args(["sh", "-c", &script]);
    #[cfg(windows)]
    cmd.args([
        "powershell.exe",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        "[Console]::Write(\"[non-UTF-8 capture: literal ascii text]`nhello`n\")",
    ]);
    let out = cmd.output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["output"].as_str().unwrap(), text);
    assert_eq!(report["tokens_saved"].as_i64().unwrap(), 0);
}
