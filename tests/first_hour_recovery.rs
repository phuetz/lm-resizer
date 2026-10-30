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
