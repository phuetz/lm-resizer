//! In-memory CCR backend.
//!
//! Process-local store backed by [`DashMap`] (sharded concurrent hash
//! map). Distinct keys never contend on the read path; writes and
//! capacity-bound eviction share a lock for a strict capacity bound.
//!
//! This is the **test-default** backend. Production deployments use
//! [`super::sqlite::SqliteCcrStore`] or [`super::redis::RedisCcrStore`]
//! which are persistent across worker restarts and shareable across
//! workers (see `RUST_DEV.md` "Multi-worker deployment").

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use dashmap::DashMap;

// Monotonic clock shim: real `std::time::Instant` on native, a zero-cost
// stand-in on wasm32 (where `Instant::now()` panics). On wasm the TTL never
// fires (elapsed is always 0); capacity eviction still applies.
use crate::ccr::{CcrStore, CcrWriteError, DEFAULT_CAPACITY, DEFAULT_TTL};
use crate::monotonic::Instant;

/// In-memory CCR store backed by [`DashMap`] for sharded concurrent
/// access.
///
/// - **TTL**: 30 minutes by default. Entries past their TTL are dropped
///   on the next `get` (lazy expiry — no background reaper thread).
/// - **Capacity**: 1000 entries by default. When `put` would push us
///   past capacity, the oldest entry (per insertion order) is evicted.
/// - **Concurrency**: gets and puts on distinct keys do not contend.
///   Writes serialize on the insertion-order queue, including eviction;
///   readers do not take that lock.
pub struct InMemoryCcrStore {
    map: DashMap<String, Entry>,
    /// FIFO insertion order. Stale entries (already removed from `map`
    /// via TTL expiry) are removed during a capacity-bounded sweep.
    order: Mutex<VecDeque<(String, usize)>>,
    ttl: Duration,
    capacity: usize,
    next_generation: AtomicUsize,
}

#[derive(Clone)]
struct Entry {
    payload: String,
    inserted: Instant,
    generation: usize,
}

impl InMemoryCcrStore {
    /// Default: 1000 entries, 30-minute TTL.
    pub fn new() -> Self {
        Self::with_capacity_and_ttl(DEFAULT_CAPACITY, DEFAULT_TTL)
    }

    pub fn with_capacity_and_ttl(capacity: usize, ttl: Duration) -> Self {
        Self {
            map: DashMap::with_capacity(capacity),
            order: Mutex::new(VecDeque::with_capacity(capacity)),
            ttl,
            capacity,
            next_generation: AtomicUsize::new(0),
        }
    }
}

impl InMemoryCcrStore {
    // The predicate and hook make the expired-read / refresh interleaving
    // deterministic in tests while production uses the monotonic clock.
    fn get_with_expiry(
        &self,
        hash: &str,
        is_expired: impl Fn(&Entry) -> bool,
        before_remove: impl FnOnce(),
    ) -> Option<String> {
        if let Some(entry) = self.map.get(hash) {
            if !is_expired(&entry) {
                return Some(entry.payload.clone());
            }
        } else {
            return None;
        }
        // Out-of-band path: the entry exists and looks expired. Re-check
        // under the shard write lock; if it's still expired, evict.
        // Otherwise (a concurrent `put` refreshed it) leave it alone
        // and re-fetch its payload.
        before_remove();
        let was_removed = self
            .map
            .remove_if(hash, |_, entry| is_expired(entry))
            .is_some();
        if was_removed {
            None
        } else {
            // Concurrent refresh — return the fresh payload.
            self.map.get(hash).map(|e| e.payload.clone())
        }
    }
}

impl Default for InMemoryCcrStore {
    fn default() -> Self {
        Self::new()
    }
}

impl CcrStore for InMemoryCcrStore {
    fn try_put(&self, hash: &str, payload: &str) -> Result<(), CcrWriteError> {
        self.put(hash, payload);
        if self.get(hash).as_deref() == Some(payload) {
            Ok(())
        } else {
            Err(CcrWriteError(
                "memory store did not retain the payload".into(),
            ))
        }
    }

    fn put(&self, hash: &str, payload: &str) {
        // Serialize insertions and eviction together so concurrent writers cannot
        // exceed capacity or leave an insertion untracked by the FIFO.
        let mut order = self.order.lock().expect("ccr order mutex poisoned");
        if self.capacity == 0 {
            return;
        }
        // Idempotent re-store fast-path: same hash → overwrite payload
        // in place, leave the order queue alone. Common when the same
        // tool output flows through multiple times in a session.
        if let Some(mut existing) = self.map.get_mut(hash) {
            existing.payload = payload.to_string();
            existing.inserted = Instant::now();
            return;
        }

        // Expired reads can leave stale records even while the map is empty.
        // Compact the entire queue when it reaches capacity, independently of
        // map size, then evict live entries until there is room.
        if order.len() >= self.capacity {
            order.retain(|(key, generation)| {
                self.map
                    .get(key)
                    .is_some_and(|entry| entry.generation == *generation)
            });
        }
        while self.map.len() >= self.capacity {
            let Some((oldest, generation)) = order.pop_front() else {
                break;
            };
            self.map
                .remove_if(&oldest, |_, entry| entry.generation == generation);
        }

        use dashmap::mapref::entry::Entry as DashEntry;
        match self.map.entry(hash.to_string()) {
            DashEntry::Occupied(mut o) => {
                // Raced with another thread that inserted it.
                // Just update the payload/time, keeping the old generation.
                let existing = o.get_mut();
                existing.payload = payload.to_string();
                existing.inserted = Instant::now();
            }
            DashEntry::Vacant(v) => {
                let gen = self.next_generation.fetch_add(1, Ordering::Relaxed);
                v.insert(Entry {
                    payload: payload.to_string(),
                    inserted: Instant::now(),
                    generation: gen,
                });
                order.push_back((hash.to_string(), gen));
            }
        }
    }

    fn get(&self, hash: &str) -> Option<String> {
        self.get_with_expiry(hash, |entry| entry.inserted.elapsed() > self.ttl, || {})
    }

    fn len(&self) -> usize {
        self.map.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_expiry_keeps_queue_bounded() {
        let store = InMemoryCcrStore::with_capacity_and_ttl(2, DEFAULT_TTL);
        for _ in 0..10_000 {
            store.put("k", "v");
            assert_eq!(store.get_with_expiry("k", |_| true, || {}), None);
        }
        assert_eq!(store.len(), 0);
        assert!(store.order.lock().unwrap().len() <= 2);
    }

    #[test]
    fn concurrent_inserts_keep_capacity_and_queue_bounded() {
        let store = std::sync::Arc::new(InMemoryCcrStore::with_capacity_and_ttl(2, DEFAULT_TTL));
        std::thread::scope(|scope| {
            for tid in 0..8 {
                let store = &store;
                scope.spawn(move || {
                    for i in 0..500 {
                        store.put(&format!("{tid}-{i}"), "v");
                    }
                });
            }
        });
        assert!(store.len() <= 2, "map size {}", store.len());
        assert!(store.order.lock().unwrap().len() <= 2);
    }

    #[test]
    fn put_then_get_returns_payload() {
        let store = InMemoryCcrStore::new();
        store.put("abc123", r#"[{"id":1}]"#);
        assert_eq!(store.get("abc123"), Some(r#"[{"id":1}]"#.to_string()));
    }

    #[test]
    fn missing_hash_returns_none() {
        let store = InMemoryCcrStore::new();
        assert_eq!(store.get("never_stored"), None);
    }

    #[test]
    fn put_overwrites_under_same_hash() {
        let store = InMemoryCcrStore::new();
        store.put("h", "first");
        store.put("h", "second");
        assert_eq!(store.get("h"), Some("second".to_string()));
        assert_eq!(store.len(), 1);
    }

    #[test]
    fn capacity_evicts_oldest() {
        let store = InMemoryCcrStore::with_capacity_and_ttl(2, DEFAULT_TTL);
        store.put("a", "1");
        store.put("b", "2");
        store.put("c", "3");
        assert_eq!(store.len(), 2);
        assert_eq!(store.get("a"), None);
        assert_eq!(store.get("b"), Some("2".to_string()));
        assert_eq!(store.get("c"), Some("3".to_string()));
    }

    #[test]
    fn expired_entries_are_dropped_on_get() {
        let store = InMemoryCcrStore::with_capacity_and_ttl(10, Duration::from_millis(10));
        store.put("a", "1");
        std::thread::sleep(Duration::from_millis(25));
        assert_eq!(store.get("a"), None);
        assert_eq!(store.len(), 0);
    }

    #[test]
    fn eviction_does_not_remove_reinserted_fresh_entry() {
        let store = InMemoryCcrStore::with_capacity_and_ttl(2, Duration::from_millis(100));
        store.put("a", "1");
        std::thread::sleep(Duration::from_millis(150));
        assert_eq!(store.get("a"), None);
        store.put("b", "2");
        store.put("a", "1_new");
        store.put("c", "3");

        assert_eq!(store.get("a"), Some("1_new".to_string()));
        assert_eq!(store.get("b"), None);
        assert_eq!(store.get("c"), Some("3".to_string()));
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn store_is_send_sync() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<InMemoryCcrStore>();
    }

    #[test]
    fn trait_object_is_usable() {
        let store: Box<dyn CcrStore> = Box::new(InMemoryCcrStore::new());
        store.put("h", "v");
        assert_eq!(store.get("h"), Some("v".to_string()));
        assert!(!store.is_empty());
    }

    #[test]
    fn concurrent_puts_and_gets_do_not_corrupt() {
        // Smoke test for the concurrent design — N threads each do
        // P puts and P gets against distinct keys. Every key written
        // must be readable afterwards.
        use std::sync::Arc;
        use std::thread;

        let store = Arc::new(InMemoryCcrStore::with_capacity_and_ttl(10_000, DEFAULT_TTL));
        let n_threads = 8;
        let per_thread = 200;

        let mut handles = Vec::new();
        for tid in 0..n_threads {
            let s = store.clone();
            handles.push(thread::spawn(move || {
                for i in 0..per_thread {
                    let key = format!("t{tid}_k{i}");
                    let val = format!("v{tid}_{i}");
                    s.put(&key, &val);
                }
                for i in 0..per_thread {
                    let key = format!("t{tid}_k{i}");
                    let got = s.get(&key);
                    assert_eq!(got, Some(format!("v{tid}_{i}")));
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }
        assert_eq!(store.len(), n_threads * per_thread);
    }

    #[test]
    fn expired_get_does_not_wipe_concurrent_refresh() {
        use std::sync::{Arc, Barrier};
        use std::thread;

        let store = Arc::new(InMemoryCcrStore::new());
        store.put("shared_key", "expired");
        let observed = Arc::new(Barrier::new(2));
        let refreshed = Arc::new(Barrier::new(2));
        let reader = {
            let store = Arc::clone(&store);
            let observed = Arc::clone(&observed);
            let refreshed = Arc::clone(&refreshed);
            thread::spawn(move || {
                store.get_with_expiry(
                    "shared_key",
                    |entry| entry.payload == "expired",
                    || {
                        observed.wait();
                        refreshed.wait();
                    },
                )
            })
        };
        observed.wait();
        store.put("shared_key", "fresh");
        refreshed.wait();
        assert_eq!(reader.join().unwrap().as_deref(), Some("fresh"));
        assert_eq!(store.map.get("shared_key").unwrap().payload, "fresh");
    }
}
