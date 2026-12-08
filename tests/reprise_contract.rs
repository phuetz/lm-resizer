//! Portable regression contracts for capture, presentation and recovery.
use serde_json::Value;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Fixture {
    dir: tempfile::TempDir,
    program: PathBuf,
}
impl Fixture {
    fn new(name: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let program = dir
            .path()
            .join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
        let built = Command::new("rustc")
            .args(["--edition=2021", "tests/fixtures/reprise_producer.rs", "-o"])
            .arg(&program)
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .unwrap();
        assert!(built.status.success(), "{built:?}");
        Self { dir, program }
    }
    fn lm(&self, mode: &str) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
        cmd.env("LM_RESIZER_STATE_DIR", self.dir.path().join("state"))
            .env("LM_RESIZER_TRACKING", "0")
            .env("LMR_REPRISE_MODE", mode);
        cmd
    }
    fn exec(&self, mode: &str, args: &[&str], options: &[&str]) -> Output {
        self.lm(mode)
            .arg("exec")
            .args(options)
            .arg("--")
            .arg(&self.program)
            .args(args)
            .output()
            .unwrap()
    }
    fn recovered(&self, report: &Value) -> Vec<u8> {
        let id = report["tee_hint"]
            .as_str()
            .unwrap()
            .strip_prefix("[raw: ")
            .unwrap()
            .strip_suffix(']')
            .unwrap();
        let out = self
            .lm("unused")
            .args(["tee", "read", id])
            .output()
            .unwrap();
        assert!(out.status.success());
        out.stdout
    }
}
fn report(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap()
}
fn path_bytes() -> Vec<u8> {
    (0..100)
        .flat_map(|i| format!("src/module_{i:03}.rs\0").into_bytes())
        .collect()
}

#[test]
fn reprise_sparse_nul_and_dense_binary_never_hide_errors() {
    let f = Fixture::new("reporter");
    for (mode, expected) in [
        (
            "nul-error",
            "error: undefined reference at src/facture.c:42",
        ),
        (
            "dense-error",
            "error: diagnostic must remain visible at src/facture.c:42",
        ),
    ] {
        for options in [&[][..], &["--json"][..]] {
            let out = f.exec(mode, &[], options);
            assert_eq!(out.status.code(), Some(2));
            let view = if options.is_empty() {
                String::from_utf8(out.stdout).unwrap()
            } else {
                let value = report(&out);
                let recovered = f.recovered(&value);
                assert!(recovered
                    .windows(expected.len())
                    .any(|part| part == expected.as_bytes()));
                value["output"].as_str().unwrap().to_string()
            };
            assert!(view.contains(expected), "{mode}: error absent from {view}");
            assert!(!view.contains("[binary capture:"), "{mode}: {view}");
        }
    }
}

#[test]
fn reprise_find_print0_remains_literal() {
    let f = Fixture::new("find");
    let out = f.exec("print0", &["src", "-name", "*.rs", "-print0"], &[]);
    assert!(out.status.success());
    assert_eq!(out.stdout, path_bytes());
}

#[test]
fn reprise_dense_nul_delimited_text_remains_literal() {
    let f = Fixture::new("find");
    let expected: Vec<u8> = (0..200)
        .flat_map(|i| format!("a/{i:03}\0").into_bytes())
        .collect();
    for options in [&[][..], &["--json"][..]] {
        let out = f.exec("print0-short", &["a", "-type", "f", "-print0"], options);
        assert!(out.status.success());
        if options.is_empty() {
            assert_eq!(out.stdout, expected);
        } else {
            let value = report(&out);
            assert_eq!(value["output"].as_str().unwrap().as_bytes(), expected);
            assert_eq!(f.recovered(&value), expected);
        }
    }
}

#[test]
fn reprise_grouped_views_signal_actual_omissions_and_recover_exactly() {
    for (program, mode, args) in [
        ("find", "find-many", vec!["src", "-name", "*.rs"]),
        ("rg", "search-many", vec!["--line-number", "needle", "src"]),
    ] {
        let f = Fixture::new(program);
        let out = f.exec(mode, &args, &["--json"]);
        assert!(out.status.success());
        let value = report(&out);
        let view = value["output"].as_str().unwrap();
        assert!(view.contains("[tee:"), "{program}: {view}");
        let raw = f.recovered(&value);
        assert_eq!(String::from_utf8_lossy(&raw).lines().count(), 205);
        assert!(!view.contains("module_204.rs") && !view.contains("needle 204"));

        let out = f
            .lm(mode)
            .env("LM_RESIZER_TEE", "0")
            .args(["exec", "--json", "--"])
            .arg(&f.program)
            .args(&args)
            .output()
            .unwrap();
        assert!(out.status.success());
        let without_archive = report(&out);
        assert!(without_archive["tee_hint"].is_null());
        assert_eq!(without_archive["output"].as_str().unwrap().as_bytes(), raw);
    }
}

#[test]
fn reprise_lossless_status_and_table_keep_their_reduction() {
    let git = Fixture::new("git");
    let out = git.exec("status", &["status"], &["--json"]);
    assert!(out.status.success());
    let status = report(&out);
    assert_eq!(status["output"], "main = origin/main; clean\n");
    assert!(
        status["compressed_bytes"].as_u64().unwrap() < status["original_bytes"].as_u64().unwrap()
    );
    let simple = git.exec("status-simple", &["status"], &["--json"]);
    assert!(simple.status.success());
    assert_eq!(report(&simple)["output"], "main; clean\n");

    let kube = Fixture::new("kubectl");
    let out = kube.exec("table", &["get", "pods"], &["--json"]);
    assert!(out.status.success());
    let table = report(&out);
    let view = table["output"].as_str().unwrap();
    assert!(
        view.contains("NAME | READY | STATUS | RESTARTS | AGE"),
        "{view}"
    );
    assert!(
        view.contains("web-6d4cf56db6-2xkqp | 1/1 | Running | 0 | 3d"),
        "{view}"
    );
    assert!(
        view.len() < table["original_bytes"].as_u64().unwrap() as usize,
        "{view}"
    );
}

#[test]
fn reprise_reversible_patch_keeps_its_compact_view() {
    let git = Fixture::new("git");
    let out = git.exec("git-diff", &["diff"], &["--json"]);
    assert!(out.status.success());
    let value = report(&out);
    let view = value["output"].as_str().unwrap();
    assert!(view.starts_with("Patch v2\n"), "{view}");
    assert_eq!(view.len(), 393, "{view}");
    assert!(!view.contains("[tee:"), "{view}");
}

#[test]
fn reprise_failed_cargo_fallback_keeps_failure_banner_in_all_modes() {
    let f = Fixture::new("cargo");
    for options in [&[][..], &["--json"][..], &["--stream", "--json"][..]] {
        let out = f.exec("cargo-fail", &["build"], options);
        assert_eq!(out.status.code(), Some(101));
        let view = if options.contains(&"--json") {
            report(&out)["output"].as_str().unwrap().to_string()
        } else {
            String::from_utf8(out.stdout).unwrap()
        };
        assert!(
            view.starts_with("[FAIL] Command failed (exit code: 101)\n"),
            "{options:?}: {view}"
        );
        assert!(view.contains("error[E0308]: mismatched types"));
    }
    let mut paths: Vec<PathBuf> =
        std::env::split_paths(&std::env::var_os("PATH").unwrap()).collect();
    paths.insert(0, f.dir.path().to_path_buf());
    let out = f
        .lm("cargo-fail")
        .env("PATH", std::env::join_paths(paths).unwrap())
        .args(["cargo", "build"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(101));
    assert!(String::from_utf8(out.stdout)
        .unwrap()
        .starts_with("[FAIL] Command failed (exit code: 101)\n"));

    let out = f
        .lm("cargo-fail")
        .env("LM_RESIZER_TEE", "0")
        .args(["exec", "--json", "--"])
        .arg(&f.program)
        .arg("build")
        .output()
        .unwrap();
    let value = report(&out);
    assert_eq!(out.status.code(), Some(101));
    assert!(value["tee_hint"].is_null());
    assert!(value["output"]
        .as_str()
        .unwrap()
        .starts_with("[FAIL] Command failed (exit code: 101)\n"));
}

#[test]
fn reprise_failure_banner_is_not_duplicated_on_fallback() {
    let f = Fixture::new("cargo");
    for options in [&[][..], &["--json"][..], &["--stream", "--json"][..]] {
        let out = f.exec("cargo-prefixed", &["build"], options);
        assert_eq!(out.status.code(), Some(101));
        let view = if options.contains(&"--json") {
            report(&out)["output"].as_str().unwrap().to_string()
        } else {
            String::from_utf8(out.stdout).unwrap()
        };
        assert_eq!(
            view.matches("[FAIL] Command failed (exit code:").count(),
            1,
            "{options:?}: {view}"
        );
    }
}

#[test]
fn reprise_real_binary_is_bounded_and_exactly_recoverable() {
    let f = Fixture::new("reporter");
    let out = f.exec("binary", &[], &["--json"]);
    assert!(out.status.success());
    let value = report(&out);
    let view = value["output"].as_str().unwrap();
    assert!(view.len() <= 1024 && view.contains("102400") && view.contains("[tee:"));
    assert!(view.chars().all(|c| c == '\n' || !c.is_control()));
    assert_ne!(value["filter"], "lossless:generic");
    let expected: Vec<u8> = (0..400).flat_map(|_| 0u8..=255).collect();
    assert_eq!(f.recovered(&value), expected);
}

#[test]
fn reprise_stream_json_is_strict_and_live_cross_platform() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::Duration;
    let f = Fixture::new("reporter");
    let mut child = f
        .lm("live")
        .args(["exec", "--stream", "--json", "--"])
        .arg(&f.program)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stderr = child.stderr.take().unwrap();
    let (sender, receiver) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut all = Vec::new();
        for line in BufReader::new(stderr).split(b'\n') {
            let mut line = line.unwrap();
            line.push(b'\n');
            let _ = sender.send(line.clone());
            all.extend_from_slice(&line);
        }
        all
    });
    let mut live = Vec::new();
    while live.len() < 2 {
        match receiver.recv_timeout(Duration::from_secs(5)) {
            Ok(line) if line.starts_with(b"ETUDE_") => live.push(line),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    child.stdin.take().unwrap().write_all(b"x").unwrap();
    let out = child.wait_with_output().unwrap();
    let stderr = reader.join().unwrap();
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(live.len(), 2, "{stderr:?}");
    let value = report(&out);
    assert_eq!(value["exit_code"], 7);
    assert_eq!(value["streams"]["stdout_bytes"], 13);
    assert_eq!(value["streams"]["stderr_bytes"], 13);
}

#[test]
fn reprise_summary_without_tee_keeps_complete_text() {
    let f = Fixture::new("reporter");
    let out = f
        .lm("summary")
        .env("LM_RESIZER_TEE", "0")
        .arg("summary")
        .arg("--")
        .arg(&f.program)
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("INFO boring event 000")
            && text.contains("INFO boring event 099")
            && text.contains("ERROR summary diagnostic")
    );
    assert!(!text.contains("[tee:"));
}
