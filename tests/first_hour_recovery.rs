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

#[test]
fn missing_ccr_suggests_list() {
    let dir = tempfile::tempdir().unwrap();
    let out = command(dir.path())
        .args(["retrieve", "000000000000"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stderr).contains("lm-resizer retrieve --list"));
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
