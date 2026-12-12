mod support;
use std::process::Command;
use support::*;

#[test]
fn separated_streams_keep_each_encoding_and_the_original_bytes() {
    let dir = sandbox();
    let stdout = "début UTF-8\r\n".as_bytes();
    let stderr: Vec<_> = "\u{feff}ERROR été\r\n"
        .encode_utf16()
        .flat_map(u16::to_be_bytes)
        .collect();
    for flag in ["--stream", "--raw-on-failure"] {
        let out = lm(dir.path())
            .args(["exec", "--json", flag, "--"])
            .arg(producer())
            .arg("mixed-utf16")
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(23));
        let value = report(&out);
        assert!(is_interleaving(
            &recovered(dir.path(), &value),
            stdout,
            &stderr
        ));
        let view = value["output"].as_str().unwrap();
        assert!(
            view.contains("début UTF-8\r\n\n[stderr]\nERROR été\r\n"),
            "{view}"
        );
    }
}

#[test]
fn utf16_bom_error_is_visible_and_tee_is_exact() {
    let dir = sandbox();
    let original = Command::new(producer())
        .arg("utf16")
        .output()
        .unwrap()
        .stdout;
    let out = lm(dir.path())
        .args(["exec", "--json", "--"])
        .arg(producer())
        .arg("utf16")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(23));
    let value = report(&out);
    assert!(
        value["output"]
            .as_str()
            .unwrap()
            .contains("ERROR erreur utile été résumé"),
        "{value}"
    );
    assert_eq!(recovered(dir.path(), &value), original);
}

#[cfg(windows)]
#[test]
fn cmd_unicode_output_is_readable_without_a_bom_and_recovers_exactly() {
    let dir = sandbox();
    for text in [
        "été déjà reçu".to_owned(),
        format!("début {} fin", "x".repeat(1500)),
    ] {
        let expected: Vec<_> = format!("{text}\r\n")
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        for flags in [&[][..], &["--stream"], &["--raw-on-failure"]] {
            let out = lm(dir.path())
                .args(["exec", "--json"])
                .args(flags)
                .args(["--", "cmd.exe", "/d", "/U", "/c"])
                .arg(format!("echo {text}"))
                .output()
                .unwrap();
            assert!(out.status.success(), "{out:?}");
            let value = report(&out);
            assert_eq!(value["original_bytes"], expected.len());
            assert_eq!(recovered(dir.path(), &value), expected);
            assert_eq!(value["output"], format!("{text}\r\n"), "{flags:?}");
        }
    }
}

#[cfg(windows)]
#[test]
fn cmd_unicode_stderr_is_decoded_before_adding_the_stream_label() {
    let dir = sandbox();
    let out = lm(dir.path())
        .args([
            "exec",
            "--json",
            "--stream",
            "--",
            "cmd.exe",
            "/d",
            "/u",
            "/c",
            "echo erreur été>&2",
        ])
        .output()
        .unwrap();
    assert!(out.status.success());
    let value = report(&out);
    assert_eq!(value["output"], "[stderr]\nerreur été\r\n");
    let expected: Vec<_> = "erreur été\r\n"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    assert_eq!(recovered(dir.path(), &value), expected);
}
