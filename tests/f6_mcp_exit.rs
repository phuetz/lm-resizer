use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

fn proxy_for_exit(code: i32) -> std::process::Output {
    let dir = tempfile::tempdir().unwrap();
    let mut proxy = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    proxy.args(["mcp-proxy", "--"]);
    #[cfg(windows)]
    proxy.args(["cmd.exe", "/C", &format!("exit /B {code}")]);
    #[cfg(not(windows))]
    proxy.args(["/bin/sh", "-c", &format!("exit {code}")]);
    proxy
        .env("LM_RESIZER_STORE", dir.path().join("ccr.sqlite3"))
        .env("LM_RESIZER_STATE_DIR", dir.path().join("state"))
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

#[test]
fn failed_upstream_is_reported_to_supervisor() {
    let output = proxy_for_exit(23);
    assert!(!output.status.success(), "proxy hid failure of upstream");
}

#[test]
fn successful_upstream_remains_successful() {
    assert!(proxy_for_exit(0).status.success());
}

#[test]
fn pending_request_receives_error_before_proxy_fails() {
    let dir = tempfile::tempdir().unwrap();
    let exe = env!("CARGO_BIN_EXE_lm-resizer");
    let mut proxy = Command::new(exe)
        .args([
            "mcp-proxy",
            "--",
            exe,
            "mock-mcp-server",
            "--scenario",
            "die",
        ])
        .env("LM_RESIZER_STORE", dir.path().join("ccr.sqlite3"))
        .env("LM_RESIZER_STATE_DIR", dir.path().join("state"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = proxy.stdin.take().unwrap();
    let mut output = BufReader::new(proxy.stdout.take().unwrap());
    writeln!(
        input,
        "{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{{}}}}"
    )
    .unwrap();
    input.flush().unwrap();
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&line).unwrap()["id"],
        1
    );
    writeln!(input, "{{\"jsonrpc\":\"2.0\",\"id\":99,\"method\":\"tools/call\",\"params\":{{\"name\":\"any\"}}}}").unwrap();
    input.flush().unwrap();
    line.clear();
    output.read_line(&mut line).unwrap();
    let response: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(response["id"], 99);
    assert_eq!(response["error"]["code"], -32000);
    drop(input);
    assert!(!proxy.wait().unwrap().success());
}
