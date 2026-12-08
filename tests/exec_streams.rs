//! Child stream provenance, failure output and Unix signal contracts.
#![cfg(unix)]
mod support;
use serde_json::Value;
use std::process::Command;
use support::is_interleaving;

#[test]
fn mixed_streams_keep_execution_order_and_exit_code_survives() {
    for code in [0, 37] {
        let state = tempfile::tempdir().unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("LM_RESIZER_STATE_DIR", state.path())
            .args(["exec", "--json", "--", "sh", "-c"])
            .arg(format!(
                "printf 'ok\\n'; printf 'diagnostic\\n' >&2; exit {code}"
            ))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code));
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["exit_code"], code);
        assert!(report["streams"].is_null());
        assert_eq!(report["original_bytes"], 14);
        let text = report["output"].as_str().unwrap();
        assert!(text.contains("ok\n"));
        assert_eq!(text, "ok\ndiagnostic\n");
        if code != 0 {
            assert!(report["compression_steps"]
                .as_array()
                .unwrap()
                .iter()
                .any(|step| step == "passthrough_larger"));
        }
    }
}

#[test]
fn raw_failure_keeps_whitespace_and_stderr_only_is_labeled() {
    for (script, expected) in [
        (
            "printf '  \\n'; printf 'err\\n' >&2; exit 8",
            "  \n\n[stderr]\nerr\n",
        ),
        ("printf 'err\\n' >&2; exit 8", "[stderr]\nerr\n"),
    ] {
        let state = tempfile::tempdir().unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("LM_RESIZER_STATE_DIR", state.path())
            .args([
                "exec",
                "--json",
                "--raw-on-failure",
                "--",
                "sh",
                "-c",
                script,
            ])
            .output()
            .unwrap();
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(out.status.code(), Some(8));
        assert_eq!(report["output"], expected);
        assert_eq!(report["bytes_saved"], 0);
    }
}

#[test]
fn child_signal_uses_shell_exit_convention() {
    let state = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state.path())
        .args(["exec", "--json", "--", "sh", "-c", "kill -TERM $$"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(143));
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["exit_code"], 143);
}

#[test]
fn legacy_filter_cannot_discard_the_stderr_boundary() {
    use std::os::unix::fs::PermissionsExt;
    let state = tempfile::tempdir().unwrap();
    let npm = state.path().join("npm");
    std::fs::write(&npm, "#!/bin/sh\nprintf 'warning: preserve this diagnostic\\ncontext 1\\ncontext 2\\ncontext 3\\nstdout detail\\n'\nprintf 'separate stream detail\\n' >&2\n").unwrap();
    std::fs::set_permissions(&npm, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Un script écrit à l'instant peut ne pas démarrer (« text file busy », ETXTBSY) quand un test
    // parallèle fait un fork : seul ce cas est rejoué, tout autre échec est rapporté tel quel.
    let mut out = None;
    for _ in 0..5 {
        let attempt = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("LM_RESIZER_STATE_DIR", state.path().join("state"))
            .env("LM_RESIZER_NO_TOML_FILTERS", "1")
            .args(["exec", "--raw-on-failure", "--json", "--"])
            .arg(&npm)
            // `npm run …` lance une recette de l'utilisateur, rendue brute : `install` garde la vue.
            .args(["install"])
            .output()
            .unwrap();
        let busy = String::from_utf8_lossy(&attempt.stdout).contains("ext file busy")
            || String::from_utf8_lossy(&attempt.stderr).contains("ext file busy");
        let done = attempt.status.success() || !busy;
        out = Some(attempt);
        if done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let out = out.unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["filter"], "native:packages");
    assert!(report["output"]
        .as_str()
        .unwrap()
        .contains("[stderr]\nseparate stream detail"));
}

#[test]
fn non_utf8_bytes_survive_tee_in_captured_and_streamed_execution() {
    for stream in [false, true] {
        let state = tempfile::tempdir().unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
        command
            .env("LM_RESIZER_STATE_DIR", state.path())
            .args(["exec", "--json"]);
        if stream {
            command.arg("--stream");
        }
        let out = command
            .args([
                "--",
                "sh",
                "-c",
                "printf 'caf\\351_budget.txt\\n'; printf 'err\\377\\n' >&2; exit 9",
            ])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(9));
        // In both modes stdout contains exactly one JSON report.
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let view = report["output"].as_str().unwrap();
        assert!(view.contains("non-UTF-8 capture"));
        assert!(view.contains("caf\\xE9_budget.txt"));
        assert!(!view.contains('\u{fffd}'));
        if stream {
            assert!(view.contains("[stderr]\nerr\\xFF\n"));
            assert_eq!(report["streams"]["stdout_bytes"], 16);
            assert_eq!(report["streams"]["stderr_bytes"], 5);
            assert!(is_interleaving(
                &out.stderr,
                b"caf\xe9_budget.txt\n",
                b"err\xff\n"
            ));
        } else {
            assert!(report["streams"].is_null());
        }
        let hint = report["tee_hint"].as_str().unwrap();
        let hash = hint
            .strip_prefix("[raw: ")
            .unwrap()
            .strip_suffix(']')
            .unwrap();
        // Non-UTF-8 captures escape invalid bytes as \xNN: the displayed text is
        // not the original byte sequence, so exec keeps the visible [tee:<id>] line.
        assert!(view.contains("exact bytes in tee]"));
        assert!(
            view.contains(&format!("[tee:{hash}] lm-resizer tee read {hash}")),
            "missing tee id in non-UTF-8 view: {view}"
        );
        let recovered = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("LM_RESIZER_STATE_DIR", state.path())
            .args(["tee", "read", hash])
            .output()
            .unwrap();
        assert!(recovered.status.success());
        if stream {
            // Separate pipes: exact streams, drain order between them.
            assert!(
                is_interleaving(&recovered.stdout, b"caf\xe9_budget.txt\n", b"err\xff\n"),
                "{:?}",
                recovered.stdout
            );
        } else {
            assert_eq!(recovered.stdout, b"caf\xe9_budget.txt\nerr\xff\n");
        }
    }
}

#[test]
fn find_non_utf8_filename_is_recoverable_without_replacement() {
    use std::os::unix::ffi::OsStringExt;
    let dir = tempfile::tempdir().unwrap();
    let filename = std::ffi::OsString::from_vec(b"caf\xe9_budget.txt".to_vec());
    if let Err(err) = std::fs::write(dir.path().join(filename), b"invoice") {
        // APFS stores names as UTF-8 and answers EILSEQ (92): such a file cannot
        // exist there, so `find` can never print one. Every other error still fails.
        if cfg!(target_os = "macos") && err.raw_os_error() == Some(92) {
            eprintln!("skipped: this filesystem rejects non-UTF-8 file names ({err})");
            return;
        }
        panic!("cannot create the non-UTF-8 file name: {err}");
    }
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .current_dir(dir.path())
        .env("LM_RESIZER_STATE_DIR", dir.path().join("state"))
        .args([
            "exec",
            "--json",
            "--",
            "find",
            ".",
            "-maxdepth",
            "1",
            "-type",
            "f",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    // reference's view decodes the non-UTF-8 name; only the tee is a byte-exact
    // filename oracle. Never use the displayed spelling to recover this file.
    assert!(report["output"].as_str().unwrap().contains("budget.txt"));
    let hash = report["tee_hint"]
        .as_str()
        .unwrap()
        .strip_prefix("[raw: ")
        .unwrap()
        .strip_suffix(']')
        .unwrap();
    let recovered = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", dir.path().join("state"))
        .args(["tee", "read", hash])
        .output()
        .unwrap();
    assert!(recovered.status.success());
    assert_eq!(recovered.stdout, b"./caf\xe9_budget.txt\n");
}

#[test]
fn exec_plain_non_utf8_prints_tee_read_command_and_recovers_exact_bytes() {
    let state = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state.path())
        .args(["exec", "--", "sh", "-c", "printf '\\000\\377MARQUEUR'"])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("\\xFFMARQUEUR"), "{stdout}");
    let line = stdout
        .lines()
        .find(|row| row.starts_with("[tee:") && row.contains("lm-resizer tee read "))
        .unwrap_or_else(|| panic!("missing [tee:<id>] recovery line in:\n{stdout}"));
    let id = line
        .strip_prefix("[tee:")
        .and_then(|rest| rest.split_once(']'))
        .map(|(id, _)| id)
        .unwrap();
    let recovered = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state.path())
        .args(["tee", "read", id])
        .output()
        .unwrap();
    assert!(recovered.status.success(), "{recovered:?}");
    assert_eq!(recovered.stdout, b"\x00\xffMARQUEUR");
}

#[test]
fn contract_stream_json_is_strict_and_live_on_stderr() {
    use std::io::{BufRead, BufReader, Write};
    use std::process::Stdio;
    use std::sync::mpsc;
    use std::time::Duration;

    for code in [0, 7] {
        let state = tempfile::tempdir().unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("LM_RESIZER_STATE_DIR", state.path())
            .args(["exec", "--stream", "--json", "--", "sh", "-c"])
            .arg(format!(
                "printf 'ETUDE_STDOUT\\n'; printf 'ETUDE_STDERR\\n' >&2; read reply; exit {code}"
            ))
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
            match receiver.recv_timeout(Duration::from_secs(3)) {
                Ok(line) if line.starts_with(b"ETUDE_") => live.push(line),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        child.stdin.take().unwrap().write_all(b"go\n").unwrap();
        let out = child.wait_with_output().unwrap();
        let stderr = reader.join().unwrap();
        assert_eq!(out.status.code(), Some(code));
        assert_eq!(
            live.len(),
            2,
            "both child streams must arrive before exit: {stderr:?}"
        );
        assert!(live.contains(&b"ETUDE_STDOUT\n".to_vec()));
        assert!(live.contains(&b"ETUDE_STDERR\n".to_vec()));
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(report["exit_code"], code);
        assert_eq!(report["streams"]["stdout_bytes"], 13);
        assert_eq!(report["streams"]["stderr_bytes"], 13);
    }
}

#[test]
fn contract_binary_archive_has_bounded_safe_view_and_exact_recovery() {
    let state = tempfile::tempdir().unwrap();
    let original: Vec<u8> = (0..400).flat_map(|_| 0u8..=255).collect();
    for json in [false, true] {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
        command
            .env("LM_RESIZER_STATE_DIR", state.path())
            .arg("exec");
        if json {
            command.arg("--json");
        }
        let out = command
            .args([
                "--",
                "python3",
                "-c",
                "import sys; sys.stdout.buffer.write(bytes(range(256))*400)",
            ])
            .output()
            .unwrap();
        assert!(out.status.success());
        let view = if json {
            let report: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(report["original_bytes"], 102400);
            assert_eq!(report["tee_hint"], "[raw: 27783e87963a]");
            report["output"].as_str().unwrap().to_string()
        } else {
            String::from_utf8(out.stdout).unwrap()
        };
        assert!(view.len() <= 1024, "view has {} bytes", view.len());
        assert!(view.contains("102400"), "{view}");
        assert!(view.contains("[tee:27783e87963a]"), "{view}");
        assert!(
            view.chars().all(|c| c == '\n' || !c.is_control()),
            "{view:?}"
        );
    }
    let recovered = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .env("LM_RESIZER_STATE_DIR", state.path())
        .args(["tee", "read", "27783e87963a"])
        .output()
        .unwrap();
    assert!(recovered.status.success());
    assert_eq!(recovered.stdout, original);
}

#[test]
fn contract_binary_boundaries_preserve_text_and_unarchived_bytes() {
    let state = tempfile::tempdir().unwrap();
    let run = |program: &str, disable_tee: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
        cmd.env("LM_RESIZER_STATE_DIR", state.path())
            .args(["exec", "--json"]);
        if disable_tee {
            cmd.env("LM_RESIZER_TEE", "0");
        }
        let out = cmd.args(["--", "python3", "-c", program]).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    for encoding in ["utf-16-le", "utf-16-be"] {
        let program = format!("import sys; sys.stdout.buffer.write(('\\ufeff' + 'Diagnostic été ok\\n'*100).encode('{encoding}'))");
        let report = run(&program, false);
        let view = report["output"].as_str().unwrap();
        assert!(view.contains("Diagnostic été ok"), "{view}");
        assert!(!view.contains("binary capture"), "{view}");
    }
    let mixed = run(
        "import sys; sys.stdout.buffer.write(b'A'*1500+b'\\xff'+b' DIAGNOSTIC')",
        false,
    );
    let view = mixed["output"].as_str().unwrap();
    assert!(view.contains("non-UTF-8 capture") && view.contains("\\xFF DIAGNOSTIC"));
    assert!(!view.contains("binary capture"));

    let below = run(
        "import sys; sys.stdout.buffer.write(b'A'*1801+b'\\xff'*199)",
        false,
    );
    assert!(!below["output"].as_str().unwrap().contains("binary capture"));
    let at = run(
        "import sys; sys.stdout.buffer.write(b'A'*1800+b'\\xff'*200)",
        false,
    );
    assert!(at["output"].as_str().unwrap().contains("binary capture"));
    let short = run("import sys; sys.stdout.buffer.write(b'\\0'*511)", false);
    assert!(!short["output"].as_str().unwrap().contains("binary capture"));
    let with_nuls = run("import sys; sys.stdout.buffer.write(b'\\0'*512)", false);
    assert!(with_nuls["output"]
        .as_str()
        .unwrap()
        .contains("binary capture"));

    let unarchived = run(
        "import sys; sys.stdout.buffer.write(bytes(range(256))*400)",
        true,
    );
    assert!(unarchived["tee_hint"].is_null());
    let view = unarchived["output"].as_str().unwrap();
    assert!(!view.contains("[tee:"));
    let mut expected =
        String::from("[non-UTF-8 capture: invalid bytes shown as \\xNN; no exact archive]\n");
    for _ in 0..400 {
        for byte in 0u8..=255 {
            if byte < 128 {
                expected.push(char::from(byte));
            } else {
                expected.push_str(&format!("\\x{byte:02X}"));
            }
        }
    }
    assert_eq!(view, expected);
}

#[test]
fn contract_stream_without_archive_never_repeats_raw_output() {
    for (script, expected) in [
        ("printf 'STREAM_EXACT\\n'", b"STREAM_EXACT\n".as_slice()),
        (
            "printf '\\000\\377MARQUEUR'",
            b"\x00\xffMARQUEUR".as_slice(),
        ),
    ] {
        let state = tempfile::tempdir().unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
            .env("LM_RESIZER_STATE_DIR", state.path())
            .env("LM_RESIZER_TEE", "0")
            .args(["exec", "--stream", "--", "sh", "-c", script])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stdout, expected);
        assert!(
            out.stderr.is_empty(),
            "the live output was repeated: {:?}",
            out.stderr
        );
    }
}
