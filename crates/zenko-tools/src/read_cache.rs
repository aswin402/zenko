//! Monotonic `write_epoch` O(1) read-only coherence cache with ABA race & external-drift protection.
//!
//! Inspired by `tool-lattice`'s `SpeculativePrefetchCache`:
//! - Every session maintains an atomic `write_epoch` counter (`AtomicU64`).
//! - Any mutating Zenko tool call bumps `write_epoch` in O(1) (`fetch_add(1, AcqRel)`).
//! - Read-only cache lookups require exact `entry.epoch == current_epoch`, `elapsed <= ttl`,
//!   AND (when bound to a workspace path) an unchanged `stat()` `FileFingerprint` (`dev`, `ino`,
//!   `size`, `mtime`, `ctime` on Unix) so external hand-edits (e.g. VS Code saves) invalidate
//!   immediately with zero stale reads even inside the 15s TTL window.
//! - In-flight reads capture `epoch_snap` + `FileFingerprint` BEFORE execution and refuse to
//!   populate the cache if either changed before completion (zero ABA stale insertions!).
//! - Keys are canonical sorted-key SHA-256 hashes (`compute_tool_args_hash`), so reordered
//!   JSON keys produce identical cache hits.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use zenko_core::{
    TOOL_PREFETCH_MAX_INFLIGHT_PER_SESSION, TOOL_PREFETCH_MAX_REMEMBERED_ARGS_PER_SESSION,
    TOOL_READ_CACHE_ALLOWLIST, TOOL_READ_CACHE_MAX_ENTRIES_PER_SESSION,
    TOOL_READ_CACHE_MAX_OUTPUT_BYTES, TOOL_READ_CACHE_MAX_SESSIONS, TOOL_READ_CACHE_TTL_SECS,
    ToolOutput,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct FileMetaStamp {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    #[cfg(unix)]
    mtime_sec: i64,
    #[cfg(unix)]
    mtime_nsec: i64,
    #[cfg(unix)]
    ctime_sec: i64,
    #[cfg(unix)]
    ctime_nsec: i64,
}

impl FileMetaStamp {
    fn from_path(path: &Path) -> Option<Self> {
        let meta = std::fs::metadata(path).ok()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            Some(Self {
                len: meta.len(),
                modified: meta.modified().ok(),
                dev: meta.dev(),
                ino: meta.ino(),
                mtime_sec: meta.mtime(),
                mtime_nsec: meta.mtime_nsec(),
                ctime_sec: meta.ctime(),
                ctime_nsec: meta.ctime_nsec(),
            })
        }
        #[cfg(not(unix))]
        {
            Some(Self {
                len: meta.len(),
                modified: meta.modified().ok(),
            })
        }
    }
}

/// Lightweight `stat()`-based external-drift fingerprint for workspace files/directories.
/// Detects both in-place edits and atomic temp-write+rename saves (`ino` + `ctime_nsec`).
#[derive(Debug, Clone)]
pub struct FileFingerprint {
    path: PathBuf,
    stamp: FileMetaStamp,
}

impl FileFingerprint {
    pub fn capture(path: &Path) -> Option<Self> {
        let stamp = FileMetaStamp::from_path(path)?;
        Some(Self {
            path: path.to_path_buf(),
            stamp,
        })
    }

    pub fn still_matches(&self) -> bool {
        FileMetaStamp::from_path(&self.path).is_some_and(|live| live == self.stamp)
    }
}

#[derive(Debug, Clone)]
struct CachedReadEntry {
    epoch: u64,
    inserted_at: Instant,
    fingerprint: Option<FileFingerprint>,
    is_speculative: bool,
    output: ToolOutput,
}

#[derive(Debug)]
struct SessionCacheBucket {
    write_epoch: AtomicU64,
    inflight_prefetches: Arc<AtomicUsize>,
    last_touched: Mutex<Instant>,
    entries: Mutex<HashMap<String, CachedReadEntry>>,
    last_safe_args: Mutex<HashMap<String, (Value, Instant)>>,
}

impl SessionCacheBucket {
    fn new() -> Self {
        Self {
            write_epoch: AtomicU64::new(1),
            inflight_prefetches: Arc::new(AtomicUsize::new(0)),
            last_touched: Mutex::new(Instant::now()),
            entries: Mutex::new(HashMap::new()),
            last_safe_args: Mutex::new(HashMap::new()),
        }
    }
}

/// RAII concurrency guard bounding in-flight background speculative prefetches per session.
#[derive(Debug)]
pub struct PrefetchSlotGuard {
    counter: Arc<AtomicUsize>,
}

impl Drop for PrefetchSlotGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::AcqRel);
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ReadCacheStats {
    pub hits: u64,
    pub misses: u64,
    pub stale_epoch_drops: u64,
    pub external_drift_drops: u64,
    pub aba_aborted_stores: u64,
    pub invalidations: u64,
    pub speculative_prefetches: u64,
    pub speculative_hits: u64,
    pub speculative_rejected_unsafe: u64,
}

#[derive(Debug)]
pub struct WriteEpochReadCache {
    sessions: Mutex<HashMap<String, Arc<SessionCacheBucket>>>,
    ttl: Duration,
    hits: AtomicU64,
    misses: AtomicU64,
    stale_epoch_drops: AtomicU64,
    external_drift_drops: AtomicU64,
    aba_aborted_stores: AtomicU64,
    invalidations: AtomicU64,
    speculative_prefetches: AtomicU64,
    speculative_hits: AtomicU64,
    speculative_rejected_unsafe: AtomicU64,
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
            external_drift_drops: AtomicU64::new(0),
            aba_aborted_stores: AtomicU64::new(0),
            invalidations: AtomicU64::new(0),
            speculative_prefetches: AtomicU64::new(0),
            speculative_hits: AtomicU64::new(0),
            speculative_rejected_unsafe: AtomicU64::new(0),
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

    /// Evicts expired TTL cache entries across all sessions and drops empty idle buckets.
    pub fn sweep_expired(&self) -> usize {
        let Ok(mut map) = self.sessions.lock() else {
            return 0;
        };
        let mut removed = 0usize;
        let ttl = self.ttl;
        let stale_bucket_age = ttl.saturating_mul(4).max(Duration::from_secs(60));
        let mut empty_sessions = Vec::new();
        for (sid, bucket) in map.iter() {
            if let Ok(mut entries) = bucket.entries.lock() {
                let before = entries.len();
                entries.retain(|_, entry| entry.inserted_at.elapsed() < ttl);
                removed = removed.saturating_add(before.saturating_sub(entries.len()));
                let is_empty = entries.is_empty();
                drop(entries);
                if let Ok(mut args) = bucket.last_safe_args.lock() {
                    args.retain(|_, (_, ts)| ts.elapsed() < stale_bucket_age);
                }
                if is_empty
                    && bucket
                        .last_touched
                        .lock()
                        .is_ok_and(|t| t.elapsed() >= stale_bucket_age)
                {
                    empty_sessions.push(sid.clone());
                }
            }
        }
        for sid in empty_sessions {
            map.remove(&sid);
        }
        removed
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

    /// Looks up a cached read result strictly matching `epoch_snap`, within TTL, and with
    /// zero external filesystem drift on any bound `FileFingerprint`.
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
        if entry
            .fingerprint
            .as_ref()
            .is_some_and(|fp| !fp.still_matches())
        {
            entries.remove(args_hash);
            self.external_drift_drops.fetch_add(1, Ordering::Relaxed);
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        }
        self.hits.fetch_add(1, Ordering::Relaxed);
        if entry.is_speculative {
            self.speculative_hits.fetch_add(1, Ordering::Relaxed);
        }
        Some(entry.output.clone())
    }

    /// Non-mutating check whether `(session_id, args_hash)` already has a fresh entry at `epoch_snap`.
    pub fn has_fresh(&self, session_id: &str, args_hash: &str, epoch_snap: u64) -> bool {
        let bucket = self.bucket(session_id);
        if bucket.write_epoch.load(Ordering::Acquire) != epoch_snap {
            return false;
        }
        let Ok(entries) = bucket.entries.lock() else {
            return false;
        };
        entries.get(args_hash).is_some_and(|e| {
            e.epoch == epoch_snap
                && e.inserted_at.elapsed() <= self.ttl
                && e.fingerprint.as_ref().is_none_or(FileFingerprint::still_matches)
        })
    }

    /// Remembers the most recent verified-safe read-only arguments for `tool_name` in `session_id`
    /// so cross-turn Markov speculative prefetch can warm predictable follow-up reads safely.
    pub fn remember_safe_args(&self, session_id: &str, tool_name: &str, args: Value) {
        if !Self::is_tool_allowlisted(tool_name) {
            return;
        }
        let bucket = self.bucket(session_id);
        let Ok(mut map) = bucket.last_safe_args.lock() else {
            return;
        };
        if map.len() >= TOOL_PREFETCH_MAX_REMEMBERED_ARGS_PER_SESSION
            && !map.contains_key(tool_name)
            && let Some(oldest) = map
                .iter()
                .min_by_key(|(_, (_, ts))| *ts)
                .map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
        map.insert(tool_name.to_string(), (args, Instant::now()));
    }

    /// Returns the most recently remembered verified-safe read-only arguments for `tool_name`.
    pub fn last_safe_args(&self, session_id: &str, tool_name: &str) -> Option<Value> {
        let bucket = self.bucket(session_id);
        let map = bucket.last_safe_args.lock().ok()?;
        map.get(tool_name).map(|(args, _)| args.clone())
    }

    /// Acquires a bounded in-flight speculative prefetch slot for `session_id`, returning `None`
    /// when `TOOL_PREFETCH_MAX_INFLIGHT_PER_SESSION` tasks are already running.
    pub fn try_acquire_prefetch_slot(&self, session_id: &str) -> Option<PrefetchSlotGuard> {
        let bucket = self.bucket(session_id);
        let counter = Arc::clone(&bucket.inflight_prefetches);
        let mut cur = counter.load(Ordering::Acquire);
        loop {
            if cur >= TOOL_PREFETCH_MAX_INFLIGHT_PER_SESSION {
                return None;
            }
            match counter.compare_exchange_weak(
                cur,
                cur + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => return Some(PrefetchSlotGuard { counter }),
                Err(actual) => cur = actual,
            }
        }
    }

    pub fn record_speculative_rejected_unsafe(&self) {
        self.speculative_rejected_unsafe
            .fetch_add(1, Ordering::Relaxed);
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
        self.put_internal(session_id, args_hash, epoch_snap, output, None, false)
    }

    /// Like `put_if_epoch_matches`, also verifying an optional pre-read `FileFingerprint` so
    /// external edits occurring *during* the read are never stored into cache (external ABA guard).
    pub fn put_if_epoch_matches_with_fingerprint(
        &self,
        session_id: &str,
        args_hash: String,
        epoch_snap: u64,
        output: &ToolOutput,
        fingerprint: Option<FileFingerprint>,
    ) -> bool {
        self.put_internal(session_id, args_hash, epoch_snap, output, fingerprint, false)
    }

    /// Stores a completed background Markov speculative prefetch strictly if `write_epoch` and
    /// optional `FileFingerprint` remained unchanged since spawn (zero stale reads / ABA guard).
    pub fn put_speculative_if_epoch_matches_with_fingerprint(
        &self,
        session_id: &str,
        args_hash: String,
        epoch_snap: u64,
        output: &ToolOutput,
        fingerprint: Option<FileFingerprint>,
    ) -> bool {
        let stored = self.put_internal(session_id, args_hash, epoch_snap, output, fingerprint, true);
        if stored {
            self.speculative_prefetches.fetch_add(1, Ordering::Relaxed);
        }
        stored
    }

    fn put_internal(
        &self,
        session_id: &str,
        args_hash: String,
        epoch_snap: u64,
        output: &ToolOutput,
        fingerprint: Option<FileFingerprint>,
        is_speculative: bool,
    ) -> bool {
        if output.is_error || output.content.len() > TOOL_READ_CACHE_MAX_OUTPUT_BYTES {
            return false;
        }
        if fingerprint.as_ref().is_some_and(|fp| !fp.still_matches()) {
            self.aba_aborted_stores.fetch_add(1, Ordering::Relaxed);
            self.external_drift_drops.fetch_add(1, Ordering::Relaxed);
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
                fingerprint,
                is_speculative,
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

    pub fn clear_all(&self) -> usize {
        match self.sessions.lock() {
            Ok(mut map) => {
                let count = map.len();
                map.clear();
                count
            }
            Err(_) => 0,
        }
    }

    pub fn stats(&self) -> ReadCacheStats {
        ReadCacheStats {
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
            stale_epoch_drops: self.stale_epoch_drops.load(Ordering::Relaxed),
            external_drift_drops: self.external_drift_drops.load(Ordering::Relaxed),
            aba_aborted_stores: self.aba_aborted_stores.load(Ordering::Relaxed),
            invalidations: self.invalidations.load(Ordering::Relaxed),
            speculative_prefetches: self.speculative_prefetches.load(Ordering::Relaxed),
            speculative_hits: self.speculative_hits.load(Ordering::Relaxed),
            speculative_rejected_unsafe: self.speculative_rejected_unsafe.load(Ordering::Relaxed),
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

    #[test]
    fn external_editor_drift_invalidates_cached_file_without_write_epoch_bump() {
        let dir = std::env::temp_dir().join(format!(
            "zenko_read_cache_drift_{}",
            zenko_core::new_id()
        ));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("demo.rs");
        std::fs::write(&file, "fn a() -> u32 { 1 }\n").expect("write v1");

        let cache = WriteEpochReadCache::new();
        let sid = "s_drift";
        let key = compute_tool_args_hash("read_file", &json!({"path": "demo.rs"}));
        let ep = cache.current_epoch(sid);
        let fp_v1 = FileFingerprint::capture(&file);
        assert!(fp_v1.is_some());

        assert!(cache.put_if_epoch_matches_with_fingerprint(
            sid,
            key.clone(),
            ep,
            &ToolOutput::ok("v1"),
            fp_v1.clone(),
        ));
        assert_eq!(cache.get(sid, &key, ep).map(|o| o.content), Some("v1".into()));

        // Simulate external editor save (WITHOUT bumping write_epoch!)
        std::fs::write(&file, "fn a() -> u32 { 2000 }\n").expect("external edit");
        assert!(
            cache.get(sid, &key, ep).is_none(),
            "external file edit must immediately invalidate read cache inside TTL"
        );
        assert_eq!(cache.stats().external_drift_drops, 1);

        // External in-flight ABA: stale pre-edit fingerprint MUST refuse to populate cache
        assert!(!cache.put_if_epoch_matches_with_fingerprint(
            sid,
            key.clone(),
            ep,
            &ToolOutput::ok("stale_v1"),
            fp_v1,
        ));
        assert!(cache.get(sid, &key, ep).is_none());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn speculative_prefetch_tracks_hits_bounds_inflight_and_discards_stale_epoch_on_mutation() {
        let cache = WriteEpochReadCache::new();
        let sid = "s_prefetch";
        let args = json!({ "action": "status" });
        let key = compute_tool_args_hash("git_tool", &args);

        cache.remember_safe_args(sid, "git_tool", args.clone());
        assert_eq!(cache.last_safe_args(sid, "git_tool"), Some(args));
        // Unlisted / mutating tools are never remembered for speculative replay.
        cache.remember_safe_args(sid, "write_file", json!({ "path": "a.rs" }));
        assert_eq!(cache.last_safe_args(sid, "write_file"), None);

        // Bounded per-session in-flight concurrency cap (`TOOL_PREFETCH_MAX_INFLIGHT_PER_SESSION = 2`).
        let g1 = cache.try_acquire_prefetch_slot(sid).expect("slot 1");
        let g2 = cache.try_acquire_prefetch_slot(sid).expect("slot 2");
        assert!(cache.try_acquire_prefetch_slot(sid).is_none(), "must cap at 2 in-flight");
        drop(g1);
        let g3 = cache.try_acquire_prefetch_slot(sid).expect("slot freed on drop");
        drop(g2);
        drop(g3);

        // Speculative store + hit telemetry
        let ep1 = cache.current_epoch(sid);
        assert!(!cache.has_fresh(sid, &key, ep1));
        assert!(cache.put_speculative_if_epoch_matches_with_fingerprint(
            sid,
            key.clone(),
            ep1,
            &ToolOutput::ok("clean tree"),
            None,
        ));
        assert!(cache.has_fresh(sid, &key, ep1));
        assert_eq!(cache.get(sid, &key, ep1).map(|o| o.content), Some("clean tree".into()));
        let st1 = cache.stats();
        assert_eq!(st1.speculative_prefetches, 1);
        assert_eq!(st1.speculative_hits, 1);

        // Concurrent mutation advances write_epoch -> stale in-flight speculative prefetch discarded!
        let stale_ep = cache.current_epoch(sid);
        let live_ep = cache.bump_write_epoch(sid);
        assert!(!cache.put_speculative_if_epoch_matches_with_fingerprint(
            sid,
            key.clone(),
            stale_ep,
            &ToolOutput::ok("stale speculative tree"),
            None,
        ));
        assert!(cache.get(sid, &key, live_ep).is_none());
        assert_eq!(cache.stats().aba_aborted_stores, 1);
    }
}
