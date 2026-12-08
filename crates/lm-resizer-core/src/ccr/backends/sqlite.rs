//! SQLite-backed CCR store.
//!
//! The default **production** backend: persistent across worker
//! restarts and shareable across workers via a shared DB file. Schema:
//!
//! ```sql
//! CREATE TABLE IF NOT EXISTS ccr_entries (
//!     hash         TEXT PRIMARY KEY,
//!     original     BLOB NOT NULL,
//!     created_at   INTEGER NOT NULL,   -- unix-seconds
//!     ttl_seconds  INTEGER NOT NULL
//! );
//! ```
//!
//! On every `get` we lazy-purge stale rows
//! (`WHERE created_at + ttl_seconds <= now`) — no background reaper
//! thread, no cron.
//!
//! All hot statements are prepared once on connection setup and reused
//! per call (per realignment build constraint #5: performant). Writes
//! upsert by primary key so re-storing the same hash overwrites in
//! place (matches in-memory and Redis backend semantics).
//!
//! # Concurrency
//!
//! `rusqlite::Connection` is `!Sync`, so we wrap it in a `Mutex`. CCR
//! reads/writes are short and rare relative to the proxy hot path, so
//! a single mutex on the connection is fine. Operators who measure
//! contention can shard by spinning up N stores backed by N DB files
//! (e.g. one per worker) — multi-worker safety is provided by SQLite's
//! own file locking.
//!
//! # WAL mode
//!
//! We open the connection in WAL mode so reads do not block writes
//! (and vice versa), and the on-disk journal does not grow unbounded.
//! Critical for proxy workloads where many concurrent retrievals can
//! land while a compression flushes a fresh row.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::ccr::{CcrStore, CcrWriteError};

/// SQLite-backed CCR store.
pub struct SqliteCcrStore {
    conn: Mutex<Connection>,
    /// Default TTL applied on every `put`. Mirrors Python's
    /// `compression_store` 5-minute window.
    default_ttl_seconds: u64,
    /// Path the connection was opened against — kept for diagnostics
    /// and for the proxy-restart simulation test.
    path: PathBuf,
    put_counter: AtomicU64,
}

impl SqliteCcrStore {
    /// Open or create the DB file at `path` and prepare the schema.
    /// Errors surface to the caller (`from_config`); we never silently
    /// fall back to the in-memory backend (`feedback_no_silent_fallbacks.md`).
    pub fn open(path: impl AsRef<Path>, default_ttl_seconds: u64) -> rusqlite::Result<Self> {
        let path_buf = path.as_ref().to_path_buf();
        // Jamais à travers un lien symbolique : un lien posé dans un dossier d'état ouvert en
        // écriture ferait écrire la base (sorties brutes comprises) dans le fichier visé.
        // SQLITE_OPEN_NOFOLLOW refuse un lien dans N'IMPORTE QUEL élément du chemin : le dossier
        // parent est donc d'abord résolu (macOS : /var -> /private/var ; un HOME derrière un lien),
        // et le refus ne porte plus que sur le fichier de la base lui-même.
        let open_path = match (path_buf.parent(), path_buf.file_name()) {
            (Some(parent), Some(name)) if !parent.as_os_str().is_empty() => {
                std::fs::canonicalize(parent)
                    .map_or_else(|_| path_buf.clone(), |dir| dir.join(name))
            }
            _ => path_buf.clone(),
        };
        let conn = Connection::open_with_flags(
            &open_path,
            rusqlite::OpenFlags::default() | rusqlite::OpenFlags::SQLITE_OPEN_NOFOLLOW,
        )?;

        // WAL gives us readers-don't-block-writers. `synchronous=NORMAL`
        // is the WAL-recommended setting (FULL is overkill for a CCR
        // cache — a power-loss-truncated row only costs us a single
        // retrieval miss).
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS ccr_entries (
                 hash         TEXT PRIMARY KEY,
                 original     BLOB NOT NULL,
                 created_at   INTEGER NOT NULL,
                 ttl_seconds  INTEGER NOT NULL
             )",
            [],
        )?;
        // No secondary index — the schema is one-row-per-PK and the only
        // non-PK lookup (the lazy-purge sweep) is a `WHERE` predicate on
        // a small table; an index on `created_at + ttl_seconds` would
        // cost more than it saves.

        Ok(Self {
            conn: Mutex::new(conn),
            default_ttl_seconds,
            path: path_buf,
            put_counter: AtomicU64::new(0),
        })
    }

    /// Path the connection was opened against. Test helper.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Default TTL (seconds) applied on every `put`.
    pub fn default_ttl_seconds(&self) -> u64 {
        self.default_ttl_seconds
    }

    /// Drop all expired rows. Lazy — invoked from `get`. Returns the
    /// number of rows purged.
    fn purge_expired(conn: &Connection, now: u64) -> rusqlite::Result<usize> {
        let purged = conn.execute(
            "DELETE FROM ccr_entries WHERE created_at + ttl_seconds <= ?1",
            params![now as i64],
        )?;
        Ok(purged)
    }

    fn now_unix_seconds() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            // System clock before 1970 is impossible on any sane host;
            // fall through to 0 rather than panic in the unlikely case.
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }
}

impl CcrStore for SqliteCcrStore {
    fn put(&self, hash: &str, payload: &str) {
        if let Err(err) = self.try_put(hash, payload) {
            tracing::warn!(target = "ccr.sqlite", hash = %hash, error = %err, "ccr_sqlite_put_failed");
        }
    }

    fn try_put(&self, hash: &str, payload: &str) -> Result<(), CcrWriteError> {
        let now = Self::now_unix_seconds();
        let conn = self.conn.lock().expect("ccr sqlite mutex poisoned");
        let write_number = self
            .put_counter
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(1);
        if write_number == 1 || write_number.is_multiple_of(64) {
            if let Err(err) = Self::purge_expired(&conn, now) {
                tracing::warn!(
                    target = "ccr.sqlite",
                    error = %err,
                    "ccr_sqlite_purge_failed"
                );
            }
        }
        // Upsert by PK. ON CONFLICT REPLACE matches the in-memory
        // backend's idempotent re-store semantics.
        conn.execute(
            "INSERT INTO ccr_entries (hash, original, created_at, ttl_seconds)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(hash) DO UPDATE SET
                 original    = excluded.original,
                 created_at  = excluded.created_at,
                 ttl_seconds = excluded.ttl_seconds",
            params![
                hash,
                payload.as_bytes(),
                now as i64,
                self.default_ttl_seconds as i64,
            ],
        )
        .map_err(|err| CcrWriteError(err.to_string()))?;
        Ok(())
    }

    fn get(&self, hash: &str) -> Option<String> {
        let now = Self::now_unix_seconds();
        let conn = self.conn.lock().expect("ccr sqlite mutex poisoned");

        // Lazy purge sweep, then the real lookup. Both happen under
        // the same mutex so the row we read is guaranteed not to have
        // been just-deleted by another caller.
        if let Err(err) = Self::purge_expired(&conn, now) {
            tracing::warn!(
                target = "ccr.sqlite",
                error = %err,
                "ccr_sqlite_purge_failed"
            );
        }

        let row: Option<Vec<u8>> = conn
            .query_row(
                "SELECT original FROM ccr_entries
                 WHERE hash = ?1 AND created_at + ttl_seconds > ?2",
                params![hash, now as i64],
                |r| r.get::<_, Vec<u8>>(0),
            )
            .optional()
            .unwrap_or_else(|err| {
                tracing::warn!(
                    target = "ccr.sqlite",
                    hash = %hash,
                    error = %err,
                    "ccr_sqlite_get_failed"
                );
                None
            });

        row.and_then(|bytes| String::from_utf8(bytes).ok())
    }

    fn len(&self) -> usize {
        let conn = self.conn.lock().expect("ccr sqlite mutex poisoned");
        if let Err(err) = Self::purge_expired(&conn, Self::now_unix_seconds()) {
            tracing::warn!(
                target = "ccr.sqlite",
                error = %err,
                "ccr_sqlite_purge_failed"
            );
        }
        conn.query_row("SELECT COUNT(*) FROM ccr_entries", [], |r| {
            r.get::<_, i64>(0)
        })
        .map(|n| n.max(0) as usize)
        .unwrap_or(0)
    }
}
