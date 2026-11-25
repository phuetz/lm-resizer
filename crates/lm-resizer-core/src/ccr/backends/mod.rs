//! Pluggable CCR backends — in-memory (test default), SQLite (prod
//! default), Redis (multi-worker opt-in).
//!
//! Selection is driven by [`CcrBackendConfig`]. The [`from_config`]
//! factory surfaces every backend-init failure to the caller — there
//! is no silent fallback to the in-memory backend
//! (`feedback_no_silent_fallbacks.md`).

pub mod in_memory;
#[cfg(feature = "redis")]
pub mod redis;
// The SQLite backend links bundled C SQLite and cannot target wasm32; the wasm
// build uses the in-memory store exclusively.
#[cfg(not(target_arch = "wasm32"))]
pub mod sqlite;

use std::path::PathBuf;

use thiserror::Error;

use crate::ccr::CcrStore;

#[cfg(feature = "redis")]
pub use self::redis::RedisCcrStore;
pub use in_memory::InMemoryCcrStore;
#[cfg(not(target_arch = "wasm32"))]
pub use sqlite::SqliteCcrStore;

/// Operator-visible configuration for the CCR backend. Mirrors the
/// shape the proxy will pass in once Phase C wires the runtime config
/// (`CcrConfig.backend = "sqlite" | "redis" | "in_memory"`).
#[derive(Debug, Clone)]
pub enum CcrBackendConfig {
    /// In-memory (test default). Bounded LRU; lost on restart.
    InMemory { capacity: usize, ttl_seconds: u64 },
    /// SQLite-backed (prod default). DB file at `path`; persistent.
    Sqlite { path: PathBuf, ttl_seconds: u64 },
    /// Redis-backed (multi-worker opt-in). Cfg-gated; surfaces an
    /// `UnsupportedBackend` error if the feature is not compiled in.
    Redis {
        url: String,
        ttl_seconds: u64,
        /// Key prefix; defaults to `"ccr"` when `None`.
        key_prefix: Option<String>,
    },
}

impl CcrBackendConfig {
    /// Production default: SQLite at `path`, 30-minute TTL.
    pub fn sqlite_default(path: PathBuf) -> Self {
        Self::Sqlite {
            path,
            ttl_seconds: crate::ccr::DEFAULT_TTL.as_secs(),
        }
    }

    /// In-memory with library defaults. Useful in tests.
    pub fn in_memory_default() -> Self {
        Self::InMemory {
            capacity: crate::ccr::DEFAULT_CAPACITY,
            ttl_seconds: crate::ccr::DEFAULT_TTL.as_secs(),
        }
    }
}

/// Reasons `from_config` may fail. Each variant is loud and recoverable
/// at the proxy startup boundary — the operator is told exactly what
/// went wrong rather than silently degrading to in-memory.
#[derive(Debug, Error)]
pub enum CcrBackendInitError {
    /// SQLite open / schema-create failed.
    #[cfg(not(target_arch = "wasm32"))]
    #[error("ccr sqlite backend init failed: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Redis open / PING failed (the smoke-test in `RedisCcrStore::open`).
    #[cfg(feature = "redis")]
    #[error("ccr redis backend init failed: {0}")]
    Redis(::redis::RedisError),
    /// Operator selected a backend whose feature flag was not compiled
    /// in. Loud failure rather than silent fallback.
    #[error(
        "ccr backend `{backend}` is not compiled in; rebuild with `--features {feature}` \
         or pick a different backend"
    )]
    UnsupportedBackend {
        backend: &'static str,
        feature: &'static str,
    },
}

#[cfg(feature = "redis")]
impl From<::redis::RedisError> for CcrBackendInitError {
    fn from(err: ::redis::RedisError) -> Self {
        Self::Redis(err)
    }
}

/// Construct a CCR backend from `config`. Errors surface — never falls
/// back silently. A successful return guarantees the backend has
/// already cleared its readiness check (e.g. SQLite schema is in place,
/// Redis PING returned PONG).
pub fn from_config(config: &CcrBackendConfig) -> Result<Box<dyn CcrStore>, CcrBackendInitError> {
    match config {
        CcrBackendConfig::InMemory {
            capacity,
            ttl_seconds,
        } => {
            let store = InMemoryCcrStore::with_capacity_and_ttl(
                *capacity,
                std::time::Duration::from_secs(*ttl_seconds),
            );
            tracing::info!(
                target = "ccr.backend",
                backend = "in_memory",
                capacity = *capacity,
                ttl_seconds = *ttl_seconds,
                "ccr_backend_initialized"
            );
            Ok(Box::new(store))
        }
        #[cfg(not(target_arch = "wasm32"))]
        CcrBackendConfig::Sqlite { path, ttl_seconds } => {
            let store = SqliteCcrStore::open(path, *ttl_seconds)?;
            tracing::info!(
                target = "ccr.backend",
                backend = "sqlite",
                path = %path.display(),
                ttl_seconds = *ttl_seconds,
                "ccr_backend_initialized"
            );
            Ok(Box::new(store))
        }
        // No bundled SQLite on wasm32 — loud failure rather than silent
        // fallback (the wasm host uses the in-memory store directly).
        #[cfg(target_arch = "wasm32")]
        CcrBackendConfig::Sqlite { .. } => Err(CcrBackendInitError::UnsupportedBackend {
            backend: "sqlite",
            feature: "native",
        }),
        #[cfg(feature = "redis")]
        CcrBackendConfig::Redis {
            url,
            ttl_seconds,
            key_prefix,
        } => {
            let store = match key_prefix {
                Some(prefix) => RedisCcrStore::open_with_prefix(url, prefix.clone(), *ttl_seconds)?,
                None => RedisCcrStore::open(url, *ttl_seconds)?,
            };
            tracing::info!(
                target = "ccr.backend",
                backend = "redis",
                ttl_seconds = *ttl_seconds,
                "ccr_backend_initialized"
            );
            Ok(Box::new(store))
        }
        #[cfg(not(feature = "redis"))]
        CcrBackendConfig::Redis { .. } => Err(CcrBackendInitError::UnsupportedBackend {
            backend: "redis",
            feature: "redis",
        }),
    }
}

#[cfg(all(test, feature = "redis", not(target_arch = "wasm32")))]
mod redis_logging_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct Capture(Arc<Mutex<Vec<u8>>>);
    impl Write for Capture {
        fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(data);
            Ok(data.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn redis_initialization_does_not_log_credentials() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            socket
                .set_read_timeout(Some(std::time::Duration::from_secs(10)))
                .unwrap();
            let mut reader = BufReader::new(socket.try_clone().unwrap());
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 {
                    break;
                }
                if !line.starts_with('*') {
                    break;
                }
                let n: usize = line[1..].trim().parse().unwrap();
                let mut args = Vec::new();
                for _ in 0..n {
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    line.clear();
                    reader.read_line(&mut line).unwrap();
                    args.push(line.trim().to_owned());
                }
                if args[0].eq_ignore_ascii_case("PING") {
                    socket.write_all(b"+PONG\r\n").unwrap();
                } else {
                    socket.write_all(b"+OK\r\n").unwrap();
                }
            }
        });
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let writer = Capture(Arc::clone(&bytes));
        let subscriber = tracing_subscriber::fmt()
            .without_time()
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::with_default(subscriber, || {
            let config = CcrBackendConfig::Redis {
                url: format!("redis://synthetic-user:synthetic-password@127.0.0.1:{port}/"),
                ttl_seconds: 60,
                key_prefix: None,
            };
            drop(from_config(&config).unwrap());
        });
        server.join().unwrap();
        let output = String::from_utf8(bytes.lock().unwrap().clone()).unwrap();
        assert!(output.contains("ccr_backend_initialized"));
        assert!(!output.contains("synthetic-user"));
        assert!(!output.contains("synthetic-password"));
    }
}
