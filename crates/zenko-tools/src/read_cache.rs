//! Monotonic `write_epoch` O(1) read-only coherence cache with ABA race protection.
//!
//! Inspired by `tool-lattice`'s `SpeculativePrefetchCache`:
//! - Every session maintains an atomic `write_epoch` counter (`AtomicU64`).
//! - Any mutating tool call bumps `write_epoch` in O(1) (`fetch_add(1, AcqRel)`).
//! - Read-only cache lookups require exact `entry.epoch == current_epoch` and `elapsed <= ttl`.
//! - In-flight reads capture `epoch_snap` BEFORE execution and refuse to populate the cache
//!   if `current_epoch != epoch_snap` upon completion (zero ABA stale insertions!).
//! - Keys are canonical sorted-key SHA-256 hashes (`compute_tool_args_hash`), so reordered
//!   JSON keys produce identical cache hits.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use zenko_core::{
    TOOL_READ_CACHE_ALLOWLIST, TOOL_READ_CACHE_MAX_ENTRIES_PER_SESSION,
    TOOL_READ_CACHE_MAX_OUTPUT_BYTES, TOOL_READ_CACHE_MAX_SESSIONS, TOOL_READ_CACHE_TTL_SECS,
    ToolOutput,
};

#[derive(Debug, Clone)]
struct CachedReadEntry {
    epoch: u64,
    inserted_at: Instant,
    output: ToolOutput,
}

#[derive(Debug)]
struct SessionCacheBucket {
    write_epoch: AtomicU64,
    last_touched: Mutex<Instant>,
    entries: Mutex<HashMap<String, CachedReadEntry>>,
}

impl SessionCacheBucket {
    fn new() -> Self {
        Self {
            write_epoch: AtomicU64::new(1),
            last_touched: Mutex::new(Instant::now()),
            entries: Mutex::new(HashMap::new()),
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ReadCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub stale_epoch_drops: u64,
    pub aba_aborted_stores: u64,
    pub invalidations: u64,
}

#[derive(Debug)]
pub struct WriteEpochReadCache {
    sessions: Mutex<HashMap<String, Arc<SessionCacheBucket>>>,
    ttl: Duration,
    hits: AtomicU64,
    misses: AtomicU64,
    stale_epoch_drops: AtomicU64,
    aba_aborted_stores: AtomicU64,
    invalidations: AtomicU64,
}

impl Default for WriteEpochReadCache {
    fn default() -> Self {
        Self::with_ttl(Duration::from_secs(TOOL_READ_CACHE_TTL_SECS))
    }
}

impl WriteEpochReadCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_ttl(ttl: Duration) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            ttl,
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            stale_epoch_drops: AtomicU64::new(0),
            aba_aborted_stores: AtomicU64::new(0),
            invalidations: AtomicU64::new(0),
        }
    }

    /// Returns true if `tool_name` is in the deterministic workspace read-only allowlist.
    #[inline]
    pub fn is_tool_allowlisted(tool_name: &str) -> bool {
        let canonical = zenko_core::resolve_tool_name_alias(tool_name);
        TOOL_READ_CACHE_ALLOWLIST.contains(&canonical)
    }

    fn bucket(&self, session_id: &str) -> Arc<SessionCacheBucket> {
        let Ok(mut map) = self.sessions.lock() else {
            return Arc::new(SessionCacheBucket::new());
        };
        if let Some(existing) = map.get(session_id) {
            if let Ok(mut touched) = existing.last_touched.lock() {
                *touched = Instant::now();
            }
            return Arc::clone(existing);
        }
        if map.len() >= TOOL_READ_CACHE_MAX_SESSIONS
            && let Some(oldest_key) = map
                .iter()
                .min_by_key(|(_, b)| {
                    b.last_touched
                        .lock()
                        .map(|t| *t)
                        .unwrap_or_else(|_| Instant::now())
                })
                .map(|(k, _)| k.clone())
        {
            map.remove(&oldest_key);
        }
        let created = Arc::new(SessionCacheBucket::new());
        map.insert(session_id.to_string(), Arc::clone(&created));
        created
    }

    /// Snapshots the session's current `write_epoch` in O(1) before executing a read tool.
    pub fn current_epoch(&self, session_id: &str) -> u64 {
        self.bucket(session_id)
            .write_epoch
            .load(Ordering::Acquire)
    }

    /// Bumps the session's `write_epoch` in O(1) on any mutating operation, immediately
    /// invalidating all prior read entries without needing to scan or clear the cache map.
    pub fn bump_write_epoch(&self, session_id: &str) -> u64 {
        let next = self
            .bucket(session_id)
            .write_epoch
            .fetch_add(1, Ordering::AcqRel)
            .saturating_add(1);
        self.invalidations.fetch_add(1, Ordering::Relaxed);
        next
    }

    /// Looks up a cached read result strictly matching `epoch_snap` and within TTL.
    pub fn get(&self, session_id: &str, args_hash: &str, epoch_snap: u64) -> Option<ToolOutput> {
        let bucket = self.bucket(session_id);
        let live_epoch = bucket.write_epoch.load(Ordering::Acquire);
        if live_epoch != epoch_snap {
            self.stale_epoch_drops.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        let mut entries = bucket.entries.lock().ok()?;
        let Some(entry) = entries.get(args_hash) else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        if entry.epoch != live_epoch || entry.inserted_at.elapsed() > self.ttl {
            entries.remove(args_hash);
            self.stale_epoch_drops.fetch_add(1, Ordering::Relaxed);
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        self.hits.fetch_add(1, Ordering::Relaxed);
        Some(entry.output.clone())
    }

    /// Stores a read result ONLY if `write_epoch` has not advanced since `epoch_snap` (ABA guard)
    /// and the output is non-error and within bounded memory limits.
    pub fn put_if_epoch_matches(
        &self,
        session_id: &str,
        args_hash: String,
        epoch_snap: u64,
        output: &ToolOutput,
    ) -> bool {
        if output.is_error || output.content.len() > TOOL_READ_CACHE_MAX_OUTPUT_BYTES {
            return false;
        }
        let bucket = self.bucket(session_id);
        let live_epoch = bucket.write_epoch.load(Ordering::Acquire);
        if live_epoch != epoch_snap {
            self.aba_aborted_stores.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        let Ok(mut entries) = bucket.entries.lock() else {
            return false;
        };
        // Re-check epoch under the bucket lock to close any last-nanosecond ABA window.
        if bucket.write_epoch.load(Ordering::Acquire) != epoch_snap {
            self.aba_aborted_stores.fetch_add(1, Ordering::Relaxed);
            return false;
        }
        if entries.len() >= TOOL_READ_CACHE_MAX_ENTRIES_PER_SESSION {
            entries.retain(|_, v| v.epoch == epoch_snap && v.inserted_at.elapsed() <= self.ttl);
            if entries.len() >= TOOL_READ_CACHE_MAX_ENTRIES_PER_SESSION
                && let Some(oldest_k) = entries
                    .iter()
                    .min_by_key(|(_, v)| v.inserted_at)
                    .map(|(k, _)| k.clone())
            {
                entries.remove(&oldest_k);
            }
        }
        entries.insert(
            args_hash,
            CachedReadEntry {
                epoch: epoch_snap,
                inserted_at: Instant::now(),
                output: output.clone(),
            },
        );
        true
    }

    pub fn clear_session(&self, session_id: &str) {
        if let Ok(mut map) = self.sessions.lock() {
            map.remove(session_id);
        }
    }

    pub fn stats(&self) -> ReadCacheStats {
        ReadCacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
            stale_epoch_drops: self.stale_epoch_drops.load(Ordering::Relaxed),
            aba_aborted_stores: self.aba_aborted_stores.load(Ordering::Relaxed),
            invalidations: self.invalidations.load(Ordering::Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zenko_core::compute_tool_args_hash;

    #[test]
    fn write_epoch_invalidates_reads_and_blocks_aba_insertion() {
        let cache = WriteEpochReadCache::new();
        let sid = "s1";
        let key_a = compute_tool_args_hash("read_file", &json!({"path": "a.rs", "start": 1}));
        let key_b = compute_tool_args_hash("read_file", &json!({"start": 1, "path": "a.rs"}));
        assert_eq!(key_a, key_b);

        let ep1 = cache.current_epoch(sid);
        assert!(cache.get(sid, &key_a, ep1).is_none());
        assert!(cache.put_if_epoch_matches(sid, key_a.clone(), ep1, &ToolOutput::ok("v1")));
        assert_eq!(
            cache.get(sid, &key_b, ep1).map(|o| o.content),
            Some("v1".to_string())
        );

        // Concurrent mutation bumps write_epoch -> immediate O(1) invalidation + ABA guard
        let inflight_snap = cache.current_epoch(sid);
        let ep2 = cache.bump_write_epoch(sid);
        assert!(ep2 > inflight_snap);
        assert!(cache.get(sid, &key_a, ep2).is_none());
        // Stale in-flight read captured at `inflight_snap` MUST be rejected!
        assert!(!cache.put_if_epoch_matches(
            sid,
            key_a.clone(),
            inflight_snap,
            &ToolOutput::ok("stale_v1")
        ));
        assert!(cache.get(sid, &key_a, ep2).is_none());
        assert_eq!(cache.stats().aba_aborted_stores, 1);
    }
}
