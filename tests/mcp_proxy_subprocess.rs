//! Cargo supplies the executable (including the Windows suffix) to integration tests.
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_lm-resizer");

#[test]
fn mcp_proxy_is_listed_in_cli_help() {
    let help = Command::new(EXE).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("mcp-proxy"));
}

fn start_proxy(root: &Path, scenario: &str) -> Child {
    Command::new(EXE)
        .args([
            "mcp-proxy",
            "--",
            EXE,
            "mock-mcp-server",
            "--scenario",
            scenario,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env("LM_RESIZER_STORE", root.join("ccr.sqlite3"))
        .env("LM_RESIZER_STATE_DIR", root.join("state"))
        .spawn()
        .expect("must spawn mcp-proxy")
}

#[test]
fn test_subprocess_mock_server_crash_in_middle_of_exchange() {
    let store_dir = tempfile::tempdir().unwrap();
    let mut proxy = start_proxy(store_dir.path(), "die");

    let mut stdin = proxy.stdin.take().unwrap();
    let stdout = proxy.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    // 1. Initialize succeeds
    let init_req = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}).to_string();
    stdin.write_all(init_req.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();

    let mut init_res = String::new();
    reader.read_line(&mut init_res).unwrap();
    let parsed_init: Value = serde_json::from_str(&init_res).unwrap();
    assert_eq!(parsed_init["id"], 1);

    // 2. tools/call causes upstream to die
    let call_req =
        json!({"jsonrpc":"2.0","id":99,"method":"tools/call","params":{"name":"any"}}).to_string();
    stdin.write_all(call_req.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();

    // Proxy must return a clean error with id=99 instead of hanging
    let mut call_res = String::new();
    reader.read_line(&mut call_res).unwrap();
    let parsed_call: Value =
        serde_json::from_str(&call_res).expect("proxy must emit valid JSON error response");
    assert_eq!(parsed_call["id"], 99);
    assert!(
        parsed_call.get("error").is_some(),
        "response must have error field"
    );
    assert_eq!(parsed_call["error"]["code"], -32000);

    let status = proxy.wait().expect("proxy must exit without hanging");
    assert!(!status.success());
}

#[test]
fn test_subprocess_mock_server_all_scenarios() {
    let store_dir = tempfile::tempdir().unwrap();
    let mut proxy = start_proxy(store_dir.path(), "all");

    let mut stdin = proxy.stdin.take().unwrap();
    let stdout = proxy.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    // 1. tools/list intact
    let req1 = json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}).to_string();
    stdin.write_all(req1.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();

    let mut line1 = String::new();
    reader.read_line(&mut line1).unwrap();
    let res1: Value = serde_json::from_str(&line1).unwrap();
    assert_eq!(res1["id"], 1);
    assert!(res1["result"]["tools"].as_array().unwrap().len() >= 4);

    // 2. large_tool compressed + CCR
    let req2 = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"large_tool"}})
        .to_string();
    stdin.write_all(req2.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();

    let mut line2 = String::new();
    reader.read_line(&mut line2).unwrap();
    let res2: Value = serde_json::from_str(&line2).unwrap();
    assert_eq!(res2["id"], 2);
    let text2 = res2["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text2.contains("<<ccr:"));
    assert!(text2.contains("[full output: <<ccr:"));

    // 3. compact_tool unchanged
    let req3 =
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"compact_tool"}})
            .to_string();
    stdin.write_all(req3.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();

    let mut line3 = String::new();
    reader.read_line(&mut line3).unwrap();
    let res3: Value = serde_json::from_str(&line3).unwrap();
    assert_eq!(res3["id"], 3);
    assert_eq!(
        res3["result"]["content"][0]["text"],
        "compact result below threshold"
    );

    // 4. image_tool unchanged
    let req4 = json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"image_tool"}})
        .to_string();
    stdin.write_all(req4.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();

    let mut line4 = String::new();
    reader.read_line(&mut line4).unwrap();
    let res4: Value = serde_json::from_str(&line4).unwrap();
    assert_eq!(res4["id"], 4);
    assert_eq!(res4["result"]["content"][0]["type"], "image");

    drop(stdin);
    let status = proxy.wait().unwrap();
    assert!(status.success());
}

#[test]
fn test_subprocess_mock_server_concurrent_requests() {
    let store_dir = tempfile::tempdir().unwrap();
    let mut proxy = start_proxy(store_dir.path(), "concurrent");

    let mut stdin = proxy.stdin.take().unwrap();
    let stdout = proxy.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);

    let req1 =
        json!({"jsonrpc":"2.0","id":"req-1","method":"tools/call","params":{"name":"large_tool"}})
            .to_string();
    let req2 = json!({"jsonrpc":"2.0","id":"req-2","method":"tools/call","params":{"name":"compact_tool"}}).to_string();
    let req3 = json!({"jsonrpc":"2.0","id":"req-3","method":"tools/list","params":{}}).to_string();

    // Write all 3 concurrently before reading responses
    stdin.write_all(req1.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.write_all(req2.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.write_all(req3.as_bytes()).unwrap();
    stdin.write_all(b"\n").unwrap();
    stdin.flush().unwrap();

    // Expect responses for req-3, req-2, req-1 (in reverse order)
    let mut l1 = String::new();
    reader.read_line(&mut l1).unwrap();
    let p1: Value = serde_json::from_str(&l1).unwrap();
    assert_eq!(p1["id"], "req-3");
    assert!(p1["result"].get("tools").is_some());

    let mut l2 = String::new();
    reader.read_line(&mut l2).unwrap();
    let p2: Value = serde_json::from_str(&l2).unwrap();
    assert_eq!(p2["id"], "req-2");
    assert_eq!(p2["result"]["content"][0]["text"], "compact result");

    let mut l3 = String::new();
    reader.read_line(&mut l3).unwrap();
    let p3: Value = serde_json::from_str(&l3).unwrap();
    assert_eq!(p3["id"], "req-1");
    let t3 = p3["result"]["content"][0]["text"].as_str().unwrap();
    assert!(t3.contains("[full output: <<ccr:"));

    drop(stdin);
    let status = proxy.wait().unwrap();
    assert!(status.success());
}
