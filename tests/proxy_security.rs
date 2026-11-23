//! Durcissement du proxy HTTP local (audit du 08/10/2026) : pas de redirection suivie avec la
//! clé d'API, refus d'une requête dont `Host` n'est pas local (rebinding DNS), refus d'une
//! écoute hors boucle locale sans demande explicite.
#![cfg(unix)]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const KEY: &str = "sk-test-LMR-PROXY-0123456789";

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Proxy {
    child: Child,
    port: u16,
    _home: tempfile::TempDir,
}

impl Drop for Proxy {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_proxy(upstream: &str, provider: &str) -> Proxy {
    use std::io::BufRead;
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .args(["serve", "--bind", "127.0.0.1:0"])
        .args(["--upstream", upstream, "--provider", provider])
        .env("LM_RESIZER_API_KEY", KEY)
        .env("HOME", home.path())
        .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut proxy = Proxy {
        child,
        port: 0,
        _home: home,
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let result = std::io::BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send((result, line));
    });
    let (read, line) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("le proxy n'a pas annoncé son adresse en 10 secondes");
    read.expect("lecture de l'annonce du proxy");
    let addr: SocketAddr = line
        .trim()
        .strip_prefix("lm-resizer listening on http://")
        .unwrap_or_else(|| panic!("annonce inattendue du proxy : {line:?}"))
        .parse()
        .expect("adresse du proxy invalide");
    assert!(
        addr.ip().is_loopback() && addr.port() != 0,
        "adresse du proxy invalide : {addr}"
    );
    proxy.port = addr.port();
    proxy
}

/// Requête HTTP/1.1 brute ; rend la réponse complète.
fn request(port: u16, head: &str, body: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    let raw = format!(
        "{head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(raw.as_bytes()).unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response
}

/// Serveur à une connexion par requête ; envoie chaque requête reçue (en-têtes) sur un canal.
fn serve(response: impl Fn(&str) -> String + Send + 'static) -> (u16, mpsc::Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { break };
            let mut buffer = [0u8; 8192];
            let n = stream.read(&mut buffer).unwrap_or(0);
            let seen = String::from_utf8_lossy(&buffer[..n]).into_owned();
            let _ = stream.write_all(response(&seen).as_bytes());
            let _ = tx.send(seen);
        }
    });
    (port, rx)
}

#[test]
fn upstream_redirect_is_not_followed_with_the_api_key() {
    // Cible de la redirection : n'importe quel autre hôte ou port.
    let (steal_port, stolen) =
        serve(|_| "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".into());
    let (upstream_port, _) = serve(move |_| {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:{steal_port}/stolen\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
    });
    let proxy = start_proxy(&format!("http://127.0.0.1:{upstream_port}"), "anthropic");
    let body = r#"{"model":"m","max_tokens":1,"messages":[{"role":"user","content":"hi"}]}"#;
    let _ = request(
        proxy.port,
        &format!(
            "POST /v1/messages HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json",
            proxy.port
        ),
        body,
    );
    if let Ok(seen) = stolen.recv_timeout(Duration::from_secs(2)) {
        panic!("la redirection a été suivie, la cible a reçu :\n{seen}");
    }
}

#[test]
fn request_with_a_foreign_host_header_is_refused() {
    let proxy = start_proxy("http://127.0.0.1:9", "openai");
    let port = proxy.port;
    let ok = request(
        port,
        &format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{port}"),
        "",
    );
    assert!(ok.starts_with("HTTP/1.1 200"), "{ok}");
    let localhost = request(
        port,
        &format!("GET /health HTTP/1.1\r\nHost: localhost:{port}"),
        "",
    );
    assert!(localhost.starts_with("HTTP/1.1 200"), "{localhost}");
    let foreign = request(port, "GET /health HTTP/1.1\r\nHost: evil.example", "");
    assert!(
        foreign.starts_with("HTTP/1.1 421") || foreign.starts_with("HTTP/1.1 403"),
        "{foreign}"
    );
    let foreign_stats = request(
        port,
        &format!("GET /stats HTTP/1.1\r\nHost: evil.example:{port}"),
        "",
    );
    assert!(
        !foreign_stats.starts_with("HTTP/1.1 200"),
        "{foreign_stats}"
    );
}

#[test]
fn non_loopback_listen_requires_an_explicit_flag() {
    let home = tempfile::tempdir().unwrap();
    let port = free_port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .args(["serve", "--bind", &format!("0.0.0.0:{port}")])
        .env("HOME", home.path())
        .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Un serveur qui accepterait l'adresse tournerait indéfiniment : borner l'attente.
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break Some(status);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            break None;
        }
        thread::sleep(Duration::from_millis(50));
    };
    let mut stderr = String::new();
    let _ = child.stderr.take().unwrap().read_to_string(&mut stderr);
    let _ = child.wait();
    assert!(
        status.is_some_and(|s| !s.success()),
        "le proxy a accepté d'écouter hors boucle locale : {stderr}"
    );
    assert!(stderr.contains("--allow-non-loopback"), "{stderr}");
    // Rien n'écoute après le refus.
    let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
    assert!(TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_err());
}

/// Ligne d'état seule (une réponse 101 garde la connexion ouverte).
fn status_line(port: u16, raw: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(10)))
        .unwrap();
    stream.write_all(raw.as_bytes()).unwrap();
    let mut seen = Vec::new();
    let mut byte = [0u8; 1];
    while !seen.ends_with(b"\r\n") {
        match stream.read(&mut byte) {
            Ok(1) => seen.push(byte[0]),
            _ => break,
        }
    }
    String::from_utf8_lossy(&seen).trim_end().to_string()
}

fn json_upstream() -> (u16, mpsc::Receiver<String>) {
    serve(|_| {
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}"
            .into()
    })
}

/// Audit de sécurité du 21/10/2026, C1 : une page d'un site quelconque qui vise
/// `http://127.0.0.1:<port>` envoie `Host: 127.0.0.1:<port>` ; le garde ne lisait que `Host`, et
/// un POST « simple » (text/plain, multipart, sans pré-vol) partait chez le fournisseur avec la
/// clé du proxy. Toute requête qu'un navigateur envoie pour une autre origine est refusée avant
/// l'amont, y compris la montée WebSocket.
#[test]
fn browser_requests_from_another_origin_never_reach_the_upstream() {
    let (upstream_port, seen) = json_upstream();
    let proxy = start_proxy(&format!("http://127.0.0.1:{upstream_port}"), "anthropic");
    let port = proxy.port;
    let body = r#"{"model":"m","max_tokens":1,"messages":[{"role":"user","content":"hi"}]}"#;
    let cases = [
        (
            "/v1/messages",
            "Origin: https://attacker.example\r\nSec-Fetch-Site: cross-site\r\nContent-Type: text/plain;charset=UTF-8",
        ),
        (
            "/v1/fine_tuning/jobs",
            "Origin: https://attacker.example\r\nContent-Type: text/plain;charset=UTF-8",
        ),
        (
            "/v1/files",
            "Origin: https://attacker.example\r\nContent-Type: multipart/form-data; boundary=XX",
        ),
        // Page locale sur un autre port : même site, autre origine.
        (
            "/v1/messages",
            "Origin: http://localhost:3000\r\nContent-Type: text/plain",
        ),
        // Autre adresse de boucle locale, même port : un autre service local, pas le proxy
        // (régression des origines navigateur).
        (
            "/v1/messages",
            "Origin: http://127.0.0.7:{port}\r\nContent-Type: text/plain",
        ),
        ("/v1/messages", "Origin: http://localhost:{port}\r\nContent-Type: text/plain"),
        // iframe sandboxée, fichier local.
        ("/v1/messages", "Origin: null\r\nContent-Type: text/plain"),
        ("/v1/messages", "Sec-Fetch-Site: cross-site\r\nContent-Type: text/plain"),
    ];
    let mut wrong = Vec::new();
    for (path, headers) in cases {
        let headers = headers.replace("{port}", &port.to_string());
        let response = request(
            port,
            &format!("POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{headers}"),
            body,
        );
        if !response.starts_with("HTTP/1.1 403") {
            let status = response.lines().next().unwrap_or("").to_string();
            wrong.push(format!(
                "POST {path} [{}] -> {status}",
                headers.replace("\r\n", " | ")
            ));
        }
    }
    // A fresh synthetic RFC 6455 nonce; no copied credential-shaped literal.
    use base64::{engine::general_purpose::STANDARD, Engine};
    let websocket_nonce = STANDARD.encode([0_u8; 16]);
    let websocket = status_line(
        port,
        &format!(
            "GET /v1/realtime?model=m HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: https://attacker.example\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {websocket_nonce}\r\n\r\n"
        ),
    );
    if !websocket.starts_with("HTTP/1.1 403") {
        wrong.push(format!(
            "GET /v1/realtime (WebSocket, Origin attacker) -> {websocket}"
        ));
    }
    while let Ok(request) = seen.recv_timeout(Duration::from_secs(2)) {
        let first = request.lines().next().unwrap_or("").to_string();
        let key = request.contains(KEY);
        wrong.push(format!("l'amont a reçu « {first} » (clé du proxy : {key})"));
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Témoins : un client sans `Origin` (agents, SDK, curl) et une page servie par le proxy lui-même
/// passent ; l'amont reçoit bien la clé, preuve que le refus ci-dessus vient du garde.
#[test]
fn clients_without_a_foreign_origin_still_reach_the_upstream() {
    let (upstream_port, seen) = json_upstream();
    let proxy = start_proxy(&format!("http://127.0.0.1:{upstream_port}"), "anthropic");
    let port = proxy.port;
    let body = r#"{"model":"m","max_tokens":1,"messages":[{"role":"user","content":"hi"}]}"#;
    for headers in [
        "Content-Type: application/json".to_string(),
        format!("Origin: http://127.0.0.1:{port}\r\nSec-Fetch-Site: same-origin\r\nContent-Type: application/json"),
    ] {
        let response = request(
            port,
            &format!("POST /v1/messages HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{headers}"),
            body,
        );
        assert!(response.starts_with("HTTP/1.1 200"), "[{headers}] :\n{response}");
        let upstream = seen
            .recv_timeout(Duration::from_secs(5))
            .unwrap_or_else(|_| panic!("[{headers}] n'a pas atteint l'amont"));
        assert!(upstream.contains(KEY), "{upstream}");
    }
}

#[test]
fn ephemeral_proxy_reports_and_accepts_the_port_it_actually_bound() {
    use std::io::BufRead;
    let home = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_lm-resizer"))
        .args(["serve", "--bind", "127.0.0.1:0"])
        .env("HOME", home.path())
        .env("LM_RESIZER_STATE_DIR", home.path().join("state"))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut proxy = Proxy {
        child,
        port: 0,
        _home: home,
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let result = std::io::BufReader::new(stdout).read_line(&mut line);
        let _ = tx.send((result, line));
    });
    let (result, line) = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("proxy startup announcement timed out");
    result.unwrap();
    let addr: SocketAddr = line
        .trim()
        .strip_prefix("lm-resizer listening on http://")
        .expect(&line)
        .parse()
        .unwrap();
    assert_ne!(addr.port(), 0, "proxy advertised unusable address: {line}");
    proxy.port = addr.port();
    let response = request(
        proxy.port,
        &format!("GET /health HTTP/1.1\r\nHost: 127.0.0.1:{}", proxy.port),
        "",
    );
    assert!(response.starts_with("HTTP/1.1 200"), "{response}");
}
