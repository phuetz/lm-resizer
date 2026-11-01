//! The real CLI, MCP stdio and HTTP interfaces share the activity/CCR contract.
#![cfg(unix)]

use serde_json::{json, Value};
use std::io::Write;
use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

fn command(home: &std::path::Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    cmd.env("HOME", home)
        .env("LM_RESIZER_STATE_DIR", home.join("lm-resizer"))
        .env_remove("LM_RESIZER_STORE")
        .env("LM_RESIZER_TRACKING", "1")
        .env("LM_RESIZER_TEE", "1");
    cmd
}

fn seed_and_read_cli(home: &std::path::Path) -> Value {
    for text in [
        "premiere commande",
        "deuxieme commande",
        "troisieme commande",
    ] {
        let out = command(home)
            .args(["exec", "--", "printf", text])
            .output()
            .unwrap();
        assert!(out.status.success(), "{out:?}");
    }
    let out = command(home).args(["stats", "--json"]).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["exec_history"]["commands"], 3);
    assert_eq!(report["empty"], true);
    assert_eq!(report["entries_scope"], "ccr_store");
    assert_eq!(report["has_activity"], true);
    report
}

fn assert_same_report(actual: &Value, expected: &Value, surface: &str) {
    assert_eq!(
        actual["has_activity"], expected["has_activity"],
        "{surface} exposes recorded activity"
    );
    assert_eq!(
        actual["entries_scope"], "ccr_store",
        "{surface} labels CCR scope"
    );
    assert_eq!(
        actual, expected,
        "{surface} agrees with CLI on the same history"
    );
}

#[test]
fn mcp_stats_matches_cli_with_exec_history() {
    let home = tempfile::tempdir().unwrap();
    let expected = seed_and_read_cli(home.path());
    let mut child = command(home.path())
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut stdin = child.stdin.take().unwrap();
        for request in [
            json!({"jsonrpc":"2.0", "id":1, "method":"initialize", "params":{}}),
            json!({"jsonrpc":"2.0", "id":2, "method":"tools/call", "params":{"name":"lm_resizer_stats", "arguments":{}}}),
        ] {
            writeln!(stdin, "{request}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{out:?}");
    let responses: Vec<Value> = String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(responses.len(), 2);
    assert_eq!(responses[1]["result"]["isError"], false);
    let actual: Value = serde_json::from_str(
        responses[1]["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_same_report(&actual, &expected, "MCP");
}

struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[tokio::test]
async fn http_stats_matches_cli_with_exec_history() {
    let home = tempfile::tempdir().unwrap();
    let expected = seed_and_read_cli(home.path());
    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut server = Server(
        command(home.path())
            .args(["serve", "--bind", &addr.to_string()])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();
    let url = format!("http://{addr}/stats");
    for _ in 0..100 {
        if let Ok(response) = client.get(&url).send().await {
            assert!(response.status().is_success());
            let actual: Value = response.json().await.unwrap();
            assert_same_report(&actual, &expected, "HTTP");
            return;
        }
        assert!(
            server.0.try_wait().unwrap().is_none(),
            "server exited before /stats was ready"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("HTTP /stats did not become ready");
}
