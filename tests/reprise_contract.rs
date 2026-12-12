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

/// The bounded view of an archived binary capture, failure banner and
/// readable failure lines included, never exceeds this size (`src/main.rs`,
/// `BINARY_VIEW_MAX_BYTES`).
const BINARY_VIEW_MAX_BYTES: usize = 1024;

/// Checks the bounded binary view and returns it as text. The size is checked
/// first so that an unbounded dump fails with a short message.
fn check_binary_view(context: &str, view: &[u8]) -> Result<String, String> {
    if view.len() > BINARY_VIEW_MAX_BYTES {
        return Err(format!(
            "{context}: view of {} bytes, more than {BINARY_VIEW_MAX_BYTES}",
            view.len()
        ));
    }
    let view = std::str::from_utf8(view)
        .map_err(|_| format!("{context}: view is not UTF-8"))?
        .to_string();
    if !(view.contains("[binary capture:") && view.contains("[tee:")) {
        return Err(format!("{context}: not a bounded binary view: {view}"));
    }
    if !view.chars().all(|c| c == '\n' || !c.is_control()) {
        return Err(format!("{context}: control character in {view:?}"));
    }
    Ok(view)
}

fn bounded_binary_view(context: &str, view: &[u8]) -> String {
    check_binary_view(context, view).unwrap_or_else(|error| panic!("{error}"))
}

fn byte_blocks(count: usize) -> Vec<u8> {
    (0..count).flat_map(|_| 0u8..=255).collect()
}

/// Same generator as `seeded_bytes` in `tests/fixtures/reprise_producer.rs`.
fn seeded_bytes(mut state: u64, len: usize) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(len);
    while bytes.len() < len {
        state ^= state >> 12;
        state ^= state << 25;
        state ^= state >> 27;
        let word = state.wrapping_mul(0x2545_f491_4f6c_dd1d);
        bytes.extend_from_slice(&word.to_le_bytes());
    }
    bytes.truncate(len);
    bytes
}

#[test]
fn reprise_sparse_nul_and_dense_binary_never_hide_errors() {
    let f = Fixture::new("reporter");
    for (mode, expected, binary) in [
        (
            "nul-error",
            "error: undefined reference at src/facture.c:42",
            false,
        ),
        (
            "dense-error",
            "error: diagnostic must remain visible at src/facture.c:42",
            true,
        ),
    ] {
        for options in [&[][..], &["--json"][..]] {
            let out = f.exec(mode, &[], options);
            assert_eq!(out.status.code(), Some(2));
            let view = if options.is_empty() {
                out.stdout
            } else {
                let value = report(&out);
                let recovered = f.recovered(&value);
                assert!(recovered
                    .windows(expected.len())
                    .any(|part| part == expected.as_bytes()));
                value["output"].as_str().unwrap().as_bytes().to_vec()
            };
            let view = if binary {
                // 600 invalid bytes then the diagnostic: classified binary,
                // bounded, and the readable failure line is copied into the view.
                let view = bounded_binary_view(mode, &view);
                assert!(
                    view.starts_with("[FAIL] Command failed (exit code: 2)\n"),
                    "{mode}: {view}"
                );
                view
            } else {
                let view = String::from_utf8(view).unwrap();
                assert!(!view.contains("[binary capture:"), "{mode}: {view}");
                view
            };
            assert!(
                view.lines().any(|line| line == expected),
                "{mode}: error absent from {view}"
            );
        }
    }
}

/// Real binary data stays bounded whatever text it happens to contain: a real
/// executable, seeded random bytes, `×`, the word `error` and a hexadecimal
/// word between NULs (taken for a Git hash in `/usr/bin/git`). A successful
/// command shows no copied line. `tee read` returns the exact bytes.
#[test]
fn reprise_real_binaries_stay_bounded_and_exactly_recoverable() {
    let cat = Fixture::new("cat");
    let executable = cat.program.to_str().unwrap().to_string();
    let reporter = Fixture::new("reporter");
    let mut cross = byte_blocks(400);
    cross.extend_from_slice("×".as_bytes());
    let mut word = byte_blocks(200);
    word.extend_from_slice(b"\nerror\n");
    word.extend(byte_blocks(200));
    let zeros = "0".repeat(40);
    let mut hex_word = byte_blocks(400);
    hex_word.push(0);
    hex_word.extend_from_slice(zeros.as_bytes());
    hex_word.push(0);
    // (producer, mode, arguments, exact bytes, text that must stay hidden)
    type Case<'a> = (&'a Fixture, &'a str, Vec<&'a str>, Vec<u8>, &'a str);
    let cases: [Case; 5] = [
        (
            &cat,
            "cat",
            vec![executable.as_str()],
            std::fs::read(&cat.program).unwrap(),
            "",
        ),
        (
            &reporter,
            "random",
            vec![],
            seeded_bytes(0x5eed_1234_abcd_0001, 300_000),
            "",
        ),
        (&reporter, "cross", vec![], cross, "×"),
        (&reporter, "word-error", vec![], word, "error"),
        (&reporter, "hex-word", vec![], hex_word, zeros.as_str()),
    ];
    // Every case is checked before failing, so that each one shows its own result.
    let mut failures = Vec::new();
    for (fixture, mode, args, expected, hidden) in &cases {
        for options in [&[][..], &["--json"][..]] {
            let context = format!("{mode} {options:?}");
            let out = fixture.exec(mode, args, options);
            assert!(out.status.success(), "{context}");
            let checked = if options.is_empty() {
                check_binary_view(&context, &out.stdout)
            } else {
                let value = report(&out);
                assert_eq!(
                    value["original_bytes"].as_u64(),
                    Some(expected.len() as u64),
                    "{context}"
                );
                // `assert!`, not `assert_eq!`: a mismatch must not print 300 000 bytes.
                assert!(fixture.recovered(&value) == *expected, "{context}");
                check_binary_view(&context, value["output"].as_str().unwrap().as_bytes())
            };
            match checked {
                Ok(view) if view.starts_with("[FAIL]") => {
                    failures.push(format!("{context}: failure banner on success: {view}"))
                }
                Ok(view) if !hidden.is_empty() && view.contains(hidden) => {
                    failures.push(format!("{context}: `{hidden}` copied on success: {view}"))
                }
                Ok(_) => {}
                Err(error) => failures.push(error),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// A failed command keeps its readable diagnostic inside the bounded view, and
/// the view stays within the bound when there are more lines than room.
#[test]
fn reprise_failed_binary_shows_readable_failure_lines_within_the_bound() {
    let f = Fixture::new("reporter");
    let line = "error: undefined reference to `facture_total' in src/x.c:42";
    let mut expected = byte_blocks(200);
    expected.push(b'\n');
    expected.extend_from_slice(line.as_bytes());
    expected.push(b'\n');
    expected.extend(byte_blocks(200));
    for options in [&[][..], &["--json"][..]] {
        let context = format!("binary-fail {options:?}");
        let out = f.exec("binary-fail", &[], options);
        assert_eq!(out.status.code(), Some(3), "{context}");
        let view = if options.is_empty() {
            bounded_binary_view(&context, &out.stdout)
        } else {
            let value = report(&out);
            assert_eq!(value["exit_code"], 3);
            assert!(f.recovered(&value) == expected, "{context}");
            bounded_binary_view(&context, value["output"].as_str().unwrap().as_bytes())
        };
        assert!(
            view.starts_with("[FAIL] Command failed (exit code: 3)\n"),
            "{context}: {view}"
        );
        assert!(view.lines().any(|shown| shown == line), "{context}: {view}");
    }

    let out = f.exec("binary-many-fail", &[], &["--json"]);
    assert_eq!(out.status.code(), Some(4));
    let value = report(&out);
    let view = bounded_binary_view(
        "binary-many-fail",
        value["output"].as_str().unwrap().as_bytes(),
    );
    assert!(view.contains("error: diagnostic 00 "), "{view}");
    assert!(!view.contains("error: diagnostic 11 "), "{view}");
    let recovered = String::from_utf8_lossy(&f.recovered(&value)).into_owned();
    assert_eq!(recovered.matches("error: diagnostic ").count(), 12);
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
    let mut command = f.lm("live");
    #[cfg(windows)]
    let ready = f.dir.path().join("live.ready");
    #[cfg(windows)]
    command.env("LMR_REPRISE_READY", &ready);
    let mut child = command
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
    // On a busy Windows host launching the freshly linked producer can take
    // longer than the streaming deadline. Start that clock at its first write.
    #[cfg(windows)]
    let started = {
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while !ready.exists() && std::time::Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        ready.exists()
    };
    let mut live = Vec::new();
    while live.len() < 2 {
        match receiver.recv_timeout(Duration::from_secs(5)) {
            Ok(line) if line.starts_with(b"ETUDE_") => live.push(line),
            Ok(_) => {}
            Err(_) => break,
        }
    }
    let sent = child.stdin.take().unwrap().write_all(b"x");
    let out = child.wait_with_output().unwrap();
    let stderr = reader.join().unwrap();
    #[cfg(windows)]
    assert!(started, "producer readiness timeout: {stderr:?}");
    sent.unwrap();
    assert_eq!(out.status.code(), Some(7));
    assert_eq!(live.len(), 2, "{stderr:?}");
    assert!(live.iter().any(|line| line == b"ETUDE_STDOUT\n"));
    assert!(live.iter().any(|line| line == b"ETUDE_STDERR\n"));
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
