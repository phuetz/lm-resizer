//! Stream provenance contract, exercised with the same Rust producer on every platform.

mod support;
use support::*;

#[test]
fn raw_failure_view_labels_stderr_but_tee_stays_unmodified() {
    let dir = sandbox();
    let out = lm(dir.path())
        .args(["exec", "--json", "--raw-on-failure", "--"])
        .arg(producer())
        .arg("dual")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(23), "{out:?}");

    let value = report(&out);
    assert_eq!(value["streams"]["stdout_bytes"], 21);
    assert_eq!(value["streams"]["stderr_bytes"], 13);
    assert_eq!(
        value["streams"]["layout"],
        "stdout_then_stderr; [stderr] boundary; no cross-stream chronology"
    );
    assert_eq!(
        value["output"],
        "OUT begin\r\nOUT end\0\r\n\n[stderr]\nERROR été\r\n"
    );
    // Short failures keep the raw body. Status and provenance remain in metadata.
    assert_eq!(value["exit_code"], 23);
    assert_eq!(value["original_bytes"], value["compressed_bytes"]);
    assert_eq!(value["bytes_saved"], 0);
    assert_eq!(
        value["compression_steps"],
        serde_json::json!(["passthrough_larger"])
    );
    let tee = recovered(dir.path(), &value);
    assert!(
        is_interleaving(
            &tee,
            b"OUT begin\r\nOUT end\0\r\n",
            "ERROR été\r\n".as_bytes()
        ),
        "{:?}",
        String::from_utf8_lossy(&tee)
    );
}

#[test]
fn stream_keeps_live_stdout_and_stderr_on_their_native_channels() {
    let dir = sandbox();
    let out = lm(dir.path())
        .args(["exec", "--stream", "--"])
        .arg(producer())
        .arg("dual")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(23), "{out:?}");
    assert_eq!(out.stdout, b"OUT begin\r\nOUT end\0\r\n");

    // Live output has already been emitted: no second copy or synthetic footer.
    assert_eq!(out.stderr, "ERROR été\r\n".as_bytes());
}
