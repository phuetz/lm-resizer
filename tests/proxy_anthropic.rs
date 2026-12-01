use std::io::BufRead;
use std::net::SocketAddr;
use std::process::{Child, Command, Stdio};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{OriginalUri, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::{get, post};
use axum::Router;
use serde_json::{json, Value};

const PROXY_KEY: &str = "sk-ant-proxy-configured-test-key";

struct Proxy {
    child: Child,
    addr: SocketAddr,
    _home: tempfile::TempDir,
}

impl Drop for Proxy {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_proxy(extra_args: &[&str], api_key: Option<&str>) -> Proxy {
    let home = tempfile::tempdir().expect("tempdir");
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_lm-resizer"));
    cmd.args(["serve", "--bind", "127.0.0.1:0"])
        .args(extra_args)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
        .env_remove("LM_RESIZER_API_KEY")
        .env_remove("LM_RESIZER_API_KEY_FILE")
        .env_remove("LM_RESIZER_RESPONSE_STATS")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(key) = api_key {
        cmd.env("LM_RESIZER_API_KEY", key);
    }
    let mut child = cmd.spawn().expect("spawn lm-resizer serve");
    let stdout = child.stdout.take().expect("proxy stdout");
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let res = std::io::BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send((res, line));
    });
    let (read, line) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("proxy did not announce its listening address");
    read.expect("read proxy announcement");
    let addr: SocketAddr = line
        .trim()
        .strip_prefix("lm-resizer listening on http://")
        .unwrap_or_else(|| panic!("unexpected proxy announcement: {line:?}"))
        .parse()
        .expect("valid proxy address");
    Proxy {
        child,
        addr,
        _home: home,
    }
}

#[derive(Default)]
struct CapturedUpstream {
    last_method_and_uri: Option<String>,
    last_x_api_key: Option<String>,
    last_anthropic_beta: Option<String>,
    last_anthropic_version: Option<String>,
}

async fn start_mock_upstream() -> (SocketAddr, Arc<Mutex<CapturedUpstream>>) {
    let captured = Arc::new(Mutex::new(CapturedUpstream::default()));
    let app = Router::new()
        .route(
            "/v1/models",
            get(
                |State(cap): State<Arc<Mutex<CapturedUpstream>>>,
                 OriginalUri(uri): OriginalUri,
                 headers: HeaderMap| async move {
                    let mut guard = cap.lock().unwrap();
                    guard.last_method_and_uri = Some(format!("GET {uri}"));
                    guard.last_x_api_key = headers
                        .get("x-api-key")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    guard.last_anthropic_beta = headers
                        .get("anthropic-beta")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    guard.last_anthropic_version = headers
                        .get("anthropic-version")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    let body = json!({
                        "data": [{"id": "claude-sonnet-5-5", "type": "model"}],
                        "has_more": false
                    });
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .body(Body::from(body.to_string()))
                        .unwrap()
                },
            ),
        )
        .route(
            "/v1/messages",
            post(
                |State(cap): State<Arc<Mutex<CapturedUpstream>>>,
                 headers: HeaderMap,
                 body: String| async move {
                    let mut guard = cap.lock().unwrap();
                    guard.last_method_and_uri = Some("POST /v1/messages".to_string());
                    guard.last_x_api_key = headers
                        .get("x-api-key")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    guard.last_anthropic_beta = headers
                        .get("anthropic-beta")
                        .and_then(|v| v.to_str().ok())
                        .map(str::to_owned);
                    let parsed: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({}));
                    if parsed.get("model").and_then(Value::as_str) == Some("unknown-model") {
                        let err_body = json!({
                            "type": "error",
                            "error": {"type": "not_found_error", "message": "model: unknown-model"}
                        });
                        return Response::builder()
                            .status(StatusCode::NOT_FOUND)
                            .header("content-type", "application/json")
                            .body(Body::from(err_body.to_string()))
                            .unwrap();
                    }
                    let ok_body = json!({
                        "id": "msg_test_55",
                        "type": "message",
                        "role": "assistant",
                        "model": "claude-sonnet-5-5",
                        "content": [
                            {"type": "thinking", "thinking": "checking tool call"},
                            {"type": "tool_use", "id": "toolu_1", "name": "read_file", "input": {"path": "README.md"}},
                            {"type": "text", "text": "done"}
                        ],
                        "stop_reason": "tool_use",
                        "usage": {"input_tokens": 42, "output_tokens": 18}
                    });
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .body(Body::from(ok_body.to_string()))
                        .unwrap()
                },
            ),
        )
        .with_state(Arc::clone(&captured));

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (addr, captured)
}

#[tokio::test]
async fn get_v1_models_is_relayed_without_websocket_upgrade() {
    let (upstream, captured) = start_mock_upstream().await;
    let upstream_url = format!("http://{upstream}");
    let proxy = start_proxy(
        &["--upstream", &upstream_url, "--provider", "anthropic"],
        Some(PROXY_KEY),
    );
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{}/v1/models?limit=5", proxy.addr))
        .header("anthropic-beta", "interleaved-thinking-2025-05-14")
        .send()
        .await
        .expect("GET /v1/models");
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("JSON response");
    assert_eq!(json["data"][0]["id"], "claude-sonnet-5-5");

    let seen = captured.lock().unwrap();
    assert_eq!(
        seen.last_method_and_uri.as_deref(),
        Some("GET /v1/models?limit=5")
    );
    assert_eq!(seen.last_x_api_key.as_deref(), Some(PROXY_KEY));
    assert_eq!(
        seen.last_anthropic_beta.as_deref(),
        Some("interleaved-thinking-2025-05-14")
    );
    assert_eq!(seen.last_anthropic_version.as_deref(), Some("2023-06-01"));
}

#[tokio::test]
async fn get_v1_models_returns_preview_without_upstream() {
    let proxy = start_proxy(&["--provider", "anthropic"], None);
    let client = reqwest::Client::new();
    let resp = client
        .get(format!("http://{}/v1/models", proxy.addr))
        .send()
        .await
        .expect("GET /v1/models preview");
    assert_eq!(resp.status(), StatusCode::OK);
    let json: Value = resp.json().await.expect("preview JSON");
    assert_eq!(json["mode"], "preview");
    assert_eq!(json["path"], "/v1/models");
}

#[tokio::test]
async fn response_stats_off_omits_body_field_and_keeps_header() {
    let (upstream, _captured) = start_mock_upstream().await;
    let upstream_url = format!("http://{upstream}");
    let proxy = start_proxy(
        &[
            "--upstream",
            &upstream_url,
            "--provider",
            "anthropic",
            "--response-stats",
            "off",
        ],
        Some(PROXY_KEY),
    );
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("http://{}/v1/messages", proxy.addr))
        .json(&json!({
            "model": "claude-sonnet-5-5",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}]
        }))
        .send()
        .await
        .expect("POST /v1/messages");
    assert_eq!(resp.status(), StatusCode::OK);
    assert!(
        resp.headers().contains_key("x-lm-resizer-compression"),
        "x-lm-resizer-compression header must still be emitted"
    );
    let body: Value = resp.json().await.expect("JSON response");
    assert!(
        body.get("lm_resizer").is_none(),
        "lm_resizer field must be omitted when --response-stats off"
    );
    assert_eq!(body["content"][0]["type"], "thinking");
    assert_eq!(body["content"][1]["type"], "tool_use");
}

#[tokio::test]
async fn anthropic_errors_relayed_verbatim_and_client_key_never_forwarded() {
    let (upstream, captured) = start_mock_upstream().await;
    let upstream_url = format!("http://{upstream}");
    let proxy = start_proxy(
        &["--upstream", &upstream_url, "--provider", "anthropic"],
        None,
    );
    let client = reqwest::Client::new();
    let resp = client
        .post(format!("http://{}/v1/messages", proxy.addr))
        .header("x-api-key", "sk-client-must-not-be-relayed")
        .json(&json!({
            "model": "unknown-model",
            "max_tokens": 16,
            "messages": [{"role": "user", "content": "hi"}]
        }))
        .send()
        .await
        .expect("POST /v1/messages 404");
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
    let body: Value = resp.json().await.expect("error JSON");
    assert_eq!(body["error"]["type"], "not_found_error");
    assert!(body.get("lm_resizer").is_none());

    let seen = captured.lock().unwrap();
    assert_eq!(
        seen.last_x_api_key, None,
        "client x-api-key must never be forwarded by the proxy"
    );
}
