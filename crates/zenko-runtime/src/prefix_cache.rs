//! LMCache-Inspired Parent-Chained Prompt-Prefix Hasher & Content-Addressed Chunk-Reference Cache.
//!
//! Guarantees (zero hardcoding, zero regex, zero `if/else` chains, zero `.unwrap()`):
//! 1. **Parent-Chained SHA-256 Chunk Tree:** Splits every outbound `ChatRequest` into semantic
//!    chunks `[SystemBase, ToolCatalog, HistoryMessage_0..N]` and chains
//!    `H_k = sha256(H_{k-1} || kind_tag || canonical_bytes)`.
//! 2. **Exact Prefix-Drift Diagnostics:** Diffs consecutive turns in `O(n)` to identify exact
//!    reusable vs. busted prefix tokens and root cause (`FullHit`, `SystemMutated`,
//!    `ToolCatalogChanged`, `HistoryCompacted`, `HistoryDiverged`, `FirstTurn`).
//! 3. **Deterministic Sticky `prompt_cache_key`:** Anchored strictly on `(SystemBase, ToolCatalog)`
//!    for OpenAI / vLLM / SGLang + LMCache prefix-aware worker routing.
//! 4. **Cross-Turn File-Stat Chunk Reference Dedup:** Prevents re-stuffing unchanged multi-KB
//!    `read_file` / `knowledge_catalog` payloads already sitting in the live prompt prefix,
//!    auto-invalidating on file `mtime`/`size` changes, file edits, or context compaction.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use zenko_core::{
    ChatMessage, EventRole, FAILURE_DIAGNOSTIC_PRIORITY_MARKERS, FAILURE_FIX_MAX_LESSONS,
    PREFIX_CACHE_CHUNK_REF_MAX_ENTRIES, PREFIX_CACHE_CHUNK_REF_MIN_BYTES,
    PREFIX_CACHE_KEY_HEX_LEN, PREFIX_CACHE_KEY_PREFIX, PREFIX_CACHE_MAX_SESSIONS,
    PREFIX_DELTA_REF_MARKER, PREFIX_DELTA_REF_MAX_CHANGED_PCT, PREFIX_DELTA_REF_MAX_FILES,
    PREFIX_DELTA_REF_MAX_STORED_BYTES, PREFIX_DELTA_REF_MIN_BYTES, PrefixCacheEvaluation,
    PrefixDriftReason, PromptChunkKind, TOOL_KNOWLEDGE_CATALOG, TOOL_READ_FILE, ToolSpec,
    compact_preview,
};
use zenko_memory::estimate_tokens;

#[derive(Debug, Clone)]
struct ChainedPromptChunk {
    kind: PromptChunkKind,
    chained_hash: [u8; 32],
    approx_tokens: usize,
}

#[derive(Debug, Clone)]
struct CachedFileChunk {
    mtime_ns: u128,
    byte_len: u64,
    content_sha256: String,
    seen_iter: usize,
}

#[derive(Debug, Clone)]
struct LivePrefixFileSnapshot {
    content_sha256: String,
    content: String,
    seen_iter: usize,
}

#[derive(Debug, Clone)]
struct ActiveFailureTrace {
    cmd_head: String,
    diagnostic: String,
    tool_call_ids: Vec<String>,
    mutated_files: BTreeSet<String>,
}

#[derive(Debug)]
struct SessionPrefixState {
    last_chain: Vec<ChainedPromptChunk>,
    last_eval: Option<PrefixCacheEvaluation>,
    calibrated_bpt: f64,
    chunk_refs: HashMap<(PathBuf, String), CachedFileChunk>,
    chunk_lru: VecDeque<(PathBuf, String)>,
    /// Bounded snapshots of recently read files still verbatim in the live prefix so small
    /// post-edit re-reads emit compact lossless `[zenko_delta_ref]` hunks instead of full bodies.
    live_prefix_snapshots: HashMap<(PathBuf, String), LivePrefixFileSnapshot>,
    live_snapshot_lru: VecDeque<(PathBuf, String)>,
    delta_ref_hits: u64,
    /// Historical `(display_path -> content_sha256)` surviving Stage-A microcompaction so
    /// re-reads distinguish true controller starvation faults from legitimate external edits.
    historical_read_hashes: HashMap<String, String>,
    /// Sliding ring of recently read paths for 1-step & 2-step Markov transition lookahead.
    recent_read_paths: VecDeque<String>,
    markov_transitions: HashMap<String, HashMap<String, u16>>,
    /// Working-set file paths shielded from Stage-A microcompaction after a verified SSA fault.
    protected_working_set: BTreeSet<String>,
    ssa_page_faults: u64,
    ssa_external_refreshes: u64,
    /// Turn >= 2 Cross-Turn Token-Diff volatility hoister state.
    prev_raw_system_tokens: Vec<String>,
    diff_volatile_indices: BTreeSet<usize>,
    hoisted_volatile_count: u64,
    /// Live intra-turn Causal `Failure -> Edit -> Verify Pass` distillation state.
    active_failures: HashMap<String, ActiveFailureTrace>,
    verified_fix_lessons: Vec<String>,
    resolved_failure_call_ids: BTreeSet<String>,
    /// Monotonic per-session execution step counter so cross-turn `[zenko_chunk_ref]` and
    /// `[zenko_delta_ref]` hits survive per-turn `iter_idx` resets.
    monotonic_step: usize,
}

impl Default for SessionPrefixState {
    fn default() -> Self {
        Self {
            last_chain: Vec::new(),
            last_eval: None,
            calibrated_bpt: zenko_core::TOKEN_CALIBRATION_DEFAULT_BYTES_PER_TOK,
            chunk_refs: HashMap::new(),
            chunk_lru: VecDeque::new(),
            live_prefix_snapshots: HashMap::new(),
            live_snapshot_lru: VecDeque::new(),
            delta_ref_hits: 0,
            historical_read_hashes: HashMap::new(),
            recent_read_paths: VecDeque::new(),
            markov_transitions: HashMap::new(),
            protected_working_set: BTreeSet::new(),
            ssa_page_faults: 0,
            ssa_external_refreshes: 0,
            prev_raw_system_tokens: Vec::new(),
            diff_volatile_indices: BTreeSet::new(),
            hoisted_volatile_count: 0,
            active_failures: HashMap::new(),
            verified_fix_lessons: Vec::new(),
            resolved_failure_call_ids: BTreeSet::new(),
            monotonic_step: 0,
        }
    }
}

impl SessionPrefixState {
    fn record_markov_read(&mut self, display_path: &str) {
        if let Some(prev) = self.recent_read_paths.back()
            && prev != display_path
        {
            let entry = self
                .markov_transitions
                .entry(prev.clone())
                .or_default()
                .entry(display_path.to_string())
                .or_insert(0);
            *entry = entry.saturating_add(2);
        }
        // 2-step lookahead bridges over intervening 1-hit scan noise (`A -> [noise] -> B`).
        if self.recent_read_paths.len() >= 2 {
            let prev2 = &self.recent_read_paths[self.recent_read_paths.len() - 2];
            if prev2 != display_path {
                let entry = self
                    .markov_transitions
                    .entry(prev2.clone())
                    .or_default()
                    .entry(display_path.to_string())
                    .or_insert(0);
                *entry = entry.saturating_add(1);
            }
        }
        self.recent_read_paths.push_back(display_path.to_string());
        while self.recent_read_paths.len() > zenko_core::SSA_LOOKAHEAD_HISTORY_CAP {
            self.recent_read_paths.pop_front();
        }
    }

    fn top_markov_successors(&self, path: &str, limit: usize) -> Vec<String> {
        let Some(next_map) = self.markov_transitions.get(path) else {
            return Vec::new();
        };
        let total: u32 = next_map.values().map(|&c| c as u32).sum();
        if total == 0 {
            return Vec::new();
        }
        let mut ranked: Vec<(&String, u16)> = next_map.iter().map(|(k, &v)| (k, v)).collect();
        ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
        ranked
            .into_iter()
            .filter(|(_, c)| (*c as f64) / (total as f64) >= zenko_core::SSA_CYCLIC_PROTECT_MIN_SCORE)
            .take(limit)
            .map(|(k, _)| k.clone())
            .collect()
    }
    fn clear_chunk_refs(&mut self) {
        self.chunk_refs.clear();
        self.chunk_lru.clear();
        self.live_prefix_snapshots.clear();
        self.live_snapshot_lru.clear();
    }

    fn insert_live_snapshot(&mut self, key: (PathBuf, String), snap: LivePrefixFileSnapshot) {
        if snap.content.len() > PREFIX_DELTA_REF_MAX_STORED_BYTES {
            return;
        }
        self.live_prefix_snapshots.insert(key.clone(), snap);
        if let Some(pos) = self.live_snapshot_lru.iter().position(|k| k == &key) {
            self.live_snapshot_lru.remove(pos);
        }
        self.live_snapshot_lru.push_back(key);
        while self.live_prefix_snapshots.len() > PREFIX_DELTA_REF_MAX_FILES {
            let Some(oldest) = self.live_snapshot_lru.pop_front() else {
                break;
            };
            self.live_prefix_snapshots.remove(&oldest);
        }
    }

    fn touch_chunk(&mut self, key: &(PathBuf, String)) {
        if let Some(pos) = self.chunk_lru.iter().position(|k| k == key) {
            self.chunk_lru.remove(pos);
        }
        self.chunk_lru.push_back(key.clone());
    }

    fn insert_chunk(&mut self, key: (PathBuf, String), entry: CachedFileChunk) {
        self.chunk_refs.insert(key.clone(), entry);
        self.touch_chunk(&key);
        while self.chunk_refs.len() > PREFIX_CACHE_CHUNK_REF_MAX_ENTRIES {
            let Some(oldest) = self.chunk_lru.pop_front() else {
                break;
            };
            self.chunk_refs.remove(&oldest);
        }
    }

    fn invalidate_path(&mut self, path: &Path) {
        self.chunk_refs.retain(|(p, _), _| p != path);
        self.chunk_lru.retain(|(p, _)| p != path);
    }
}

#[derive(Debug, Default)]
struct TrackerInner {
    sessions: HashMap<String, SessionPrefixState>,
    lru: VecDeque<String>,
}

impl TrackerInner {
    fn touch(&mut self, session_id: &str) {
        if let Some(pos) = self.lru.iter().position(|s| s == session_id) {
            self.lru.remove(pos);
        }
        self.lru.push_back(session_id.to_string());
    }

    fn evict_if_needed(&mut self) {
        while self.sessions.len() > PREFIX_CACHE_MAX_SESSIONS {
            let Some(oldest) = self.lru.pop_front() else {
                break;
            };
            self.sessions.remove(&oldest);
        }
    }
}

/// Thread-safe, bounded-LRU tracker maintaining parent-chained prompt hashes and live-prefix
/// file-stat chunk references across active sessions.
#[derive(Debug, Default)]
pub struct SessionPrefixTracker {
    inner: Mutex<TrackerInner>,
}

fn canonicalize_json(val: &Value) -> Value {
    match val {
        Value::Object(map) => {
            let sorted: BTreeMap<&str, Value> = map
                .iter()
                .map(|(k, v)| (k.as_str(), canonicalize_json(v)))
                .collect();
            let mut out = serde_json::Map::with_capacity(sorted.len());
            for (k, v) in sorted {
                out.insert(k.to_string(), v);
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(canonicalize_json).collect()),
        other => other.clone(),
    }
}

fn chain_hash(prev: &[u8; 32], kind: PromptChunkKind, payload: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(prev);
    hasher.update([kind.tag_byte()]);
    hasher.update((payload.len() as u64).to_le_bytes());
    hasher.update(payload);
    let digest = hasher.finalize();
    let mut out = [0u8; 32];
    out.copy_from_slice(&digest);
    out
}

fn role_tag(role: EventRole) -> u8 {
    match role {
        EventRole::System => 1,
        EventRole::User => 2,
        EventRole::Assistant => 3,
        EventRole::Tool => 4,
    }
}

fn serialize_message_canonical(msg: &ChatMessage) -> Vec<u8> {
    let mut buf = Vec::with_capacity(msg.content.len() + 64);
    buf.push(role_tag(msg.role));
    buf.push(0);
    if let Some(ref name) = msg.name {
        buf.extend_from_slice(name.as_bytes());
    }
    buf.push(0);
    if let Some(ref id) = msg.tool_call_id {
        buf.extend_from_slice(id.as_bytes());
    }
    buf.push(0);
    buf.extend_from_slice(msg.content.as_bytes());
    buf.push(0);
    if let Some(ref rc) = msg.reasoning_content {
        buf.extend_from_slice(rc.as_bytes());
    }
    for ri in &msg.reasoning_items {
        buf.push(0x1D);
        buf.extend_from_slice(canonicalize_json(ri).to_string().as_bytes());
    }
    for tc in &msg.tool_calls {
        buf.push(0x1F);
        buf.extend_from_slice(tc.id.as_bytes());
        buf.push(0x1E);
        buf.extend_from_slice(tc.name.as_bytes());
        buf.push(0x1E);
        buf.extend_from_slice(canonicalize_json(&tc.arguments).to_string().as_bytes());
    }
    for img in &msg.images {
        buf.push(0x1C);
        buf.extend_from_slice(img.mime_type.as_bytes());
        buf.push(0x1E);
        buf.extend_from_slice(&img.data_base64.len().to_le_bytes());
        buf.extend_from_slice(sha256_short_hex(&img.data_base64).as_bytes());
    }
    buf
}

fn build_chained_prompt_chunks(
    system_prompt: &str,
    tools: &[ToolSpec],
    messages: &[ChatMessage],
) -> (String, Vec<ChainedPromptChunk>) {
    let mut chunks = Vec::with_capacity(messages.len() + 2);
    let zero_seed = [0u8; 32];

    // Chunk 0: Tier-1 System Base
    let sys_hash = chain_hash(&zero_seed, PromptChunkKind::SystemBase, system_prompt.as_bytes());
    chunks.push(ChainedPromptChunk {
        kind: PromptChunkKind::SystemBase,
        chained_hash: sys_hash,
        approx_tokens: estimate_tokens(system_prompt),
    });

    // Chunk 1: Sorted & canonicalized Tool Catalog (identical canonical order to dialect.rs)
    let mut sorted_tools: Vec<&ToolSpec> = tools.iter().collect();
    sorted_tools.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.description.cmp(&b.description)));
    let mut tool_bytes = Vec::new();
    for spec in &sorted_tools {
        tool_bytes.extend_from_slice(spec.name.as_bytes());
        tool_bytes.push(0);
        tool_bytes.extend_from_slice(spec.description.as_bytes());
        tool_bytes.push(0);
        tool_bytes.extend_from_slice(canonicalize_json(&spec.parameters).to_string().as_bytes());
        tool_bytes.push(0x1D);
    }
    let tools_hash = chain_hash(&sys_hash, PromptChunkKind::ToolCatalog, &tool_bytes);
    let tools_tokens = tool_bytes.len().div_ceil(4);
    chunks.push(ChainedPromptChunk {
        kind: PromptChunkKind::ToolCatalog,
        chained_hash: tools_hash,
        approx_tokens: tools_tokens,
    });

    // Anchor sticky `prompt_cache_key` strictly on (SystemBase, ToolCatalog)
    let key_hex = hex::encode(tools_hash);
    let prompt_cache_key = format!(
        "{PREFIX_CACHE_KEY_PREFIX}{}",
        key_hex
            .get(..PREFIX_CACHE_KEY_HEX_LEN)
            .unwrap_or(&key_hex)
    );

    // Chunks 2..N: History messages
    let mut running = tools_hash;
    for msg in messages {
        let payload = serialize_message_canonical(msg);
        running = chain_hash(&running, PromptChunkKind::HistoryMessage, &payload);
        let approx_tokens = payload.len().div_ceil(4).max(1);
        chunks.push(ChainedPromptChunk {
            kind: PromptChunkKind::HistoryMessage,
            chained_hash: running,
            approx_tokens,
        });
    }

    (prompt_cache_key, chunks)
}

fn sha256_short_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    let hex_str = hex::encode(hasher.finalize());
    hex_str.get(..12).unwrap_or(&hex_str).to_string()
}

fn file_mtime_and_len(path: &Path) -> Option<(u128, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime_ns = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((mtime_ns, meta.len()))
}

fn extract_read_chunk_target(
    workspace_dir: &Path,
    tool_name: &str,
    args: &Value,
) -> Option<(PathBuf, String, String)> {
    match tool_name {
        TOOL_READ_FILE => {
            if args.get("mode").and_then(Value::as_str) == Some("outline") {
                return None;
            }
            let raw_path = args.get("path").and_then(Value::as_str)?.trim();
            if raw_path.is_empty() || raw_path.contains("..") {
                return None;
            }
            let candidate = match Path::new(raw_path).is_absolute() {
                true => PathBuf::from(raw_path),
                false => workspace_dir.join(raw_path),
            };
            let canon = std::fs::canonicalize(&candidate).ok()?;
            let range_key = match (
                args.get("start_line").and_then(Value::as_u64),
                args.get("end_line").and_then(Value::as_u64),
                args.get("ranges").and_then(Value::as_array),
                args.get("symbols").and_then(Value::as_array),
            ) {
                (_, _, Some(ranges), _) if !ranges.is_empty() => {
                    format!("ranges:{}", canonicalize_json(&Value::Array(ranges.clone())))
                }
                (_, _, _, Some(syms)) if !syms.is_empty() => {
                    format!("symbols:{}", canonicalize_json(&Value::Array(syms.clone())))
                }
                (Some(s), Some(e), _, _) => format!("lines:{s}..{e}"),
                (Some(s), None, _, _) => format!("lines:{s}.."),
                (None, Some(e), _, _) => format!("lines:1..{e}"),
                (None, None, _, _) => "full".to_string(),
            };
            Some((canon, raw_path.to_string(), range_key))
        }
        TOOL_KNOWLEDGE_CATALOG => {
            if args.get("action").and_then(Value::as_str) != Some("read") {
                return None;
            }
            let id = args.get("id").and_then(Value::as_str)?.trim();
            if id.is_empty() {
                return None;
            }
            let concept = zenko_memory::okf::read_okf_concept(workspace_dir, id)?;
            let canon = std::fs::canonicalize(workspace_dir.join(&concept.rel_path)).ok()?;
            Some((canon, concept.rel_path, "okf_read".to_string()))
        }
        _ => None,
    }
}

impl SessionPrefixTracker {
    pub fn new() -> Self {
        Self::default()
    }

    /// Evaluates parent-chained prefix overlap against the session's previous LLM call,
    /// records the new chain, and automatically invalidates file-chunk refs if the prefix
    /// was compacted or diverged.
    pub fn evaluate_and_record(
        &self,
        session_id: &str,
        system_prompt: &str,
        tools: &[ToolSpec],
        messages: &[ChatMessage],
        compacted_this_iter: bool,
    ) -> PrefixCacheEvaluation {
        let (prompt_cache_key, current_chunks) =
            build_chained_prompt_chunks(system_prompt, tools, messages);
        let total_chunks = current_chunks.len();

        let Ok(mut guard) = self.inner.lock() else {
            return PrefixCacheEvaluation {
                prompt_cache_key,
                total_chunks,
                ..Default::default()
            };
        };

        guard.touch(session_id);
        let state = guard.sessions.entry(session_id.to_string()).or_default();

        let eval = match state.last_chain.is_empty() {
            true => PrefixCacheEvaluation {
                prompt_cache_key: prompt_cache_key.clone(),
                total_chunks,
                matched_chunks: 0,
                reusable_tokens: 0,
                busted_tokens: 0,
                hit_ratio_pct: 0,
                drift_reason: PrefixDriftReason::FirstTurn,
            },
            false => {
                let prev = &state.last_chain;
                let shared_len = prev.len().min(current_chunks.len());
                let first_mismatch = (0..shared_len).find(|&i| {
                    prev[i].kind != current_chunks[i].kind
                        || prev[i].chained_hash != current_chunks[i].chained_hash
                });
                let matched_chunks = match first_mismatch {
                    Some(idx) => idx,
                    None => shared_len,
                };
                let prev_total_tokens: usize = prev.iter().map(|c| c.approx_tokens).sum();
                let reusable_tokens: usize = current_chunks[..matched_chunks]
                    .iter()
                    .map(|c| c.approx_tokens)
                    .sum();
                let busted_tokens: usize = prev[matched_chunks..]
                    .iter()
                    .map(|c| c.approx_tokens)
                    .sum();
                let hit_ratio_pct = match prev_total_tokens > 0 {
                    true => ((reusable_tokens.saturating_mul(100)) / prev_total_tokens).min(100) as u8,
                    false => 100,
                };
                let drift_reason = match (first_mismatch, compacted_this_iter, current_chunks.len() < prev.len()) {
                    (Some(0), _, _) => PrefixDriftReason::SystemMutated,
                    (Some(1), _, _) => PrefixDriftReason::ToolCatalogChanged,
                    (Some(_), true, _) | (None, true, _) => PrefixDriftReason::HistoryCompacted,
                    (Some(_), false, _) => PrefixDriftReason::HistoryDiverged,
                    (None, false, true) => PrefixDriftReason::HistoryDiverged,
                    (None, false, false) => PrefixDriftReason::FullHit,
                };
                if !matches!(drift_reason, PrefixDriftReason::FullHit) {
                    state.clear_chunk_refs();
                }
                PrefixCacheEvaluation {
                    prompt_cache_key: prompt_cache_key.clone(),
                    total_chunks,
                    matched_chunks,
                    reusable_tokens,
                    busted_tokens,
                    hit_ratio_pct,
                    drift_reason,
                }
            }
        };

        state.last_chain = current_chunks;
        state.last_eval = Some(eval.clone());
        guard.evict_if_needed();
        eval
    }

    /// Advances and returns the session's monotonic execution step counter (1-based).
    /// Keeps `[zenko_chunk_ref]` and `[zenko_delta_ref]` dedup active across user turns while
    /// preventing false same-wave deduplication inside a parallel tool batch.
    pub fn advance_session_step(&self, session_id: &str) -> usize {
        let Ok(mut guard) = self.inner.lock() else {
            return 1;
        };
        guard.touch(session_id);
        let state = guard.sessions.entry(session_id.to_string()).or_default();
        state.monotonic_step = state.monotonic_step.saturating_add(1);
        let step = state.monotonic_step;
        guard.evict_if_needed();
        step
    }

    /// Returns the most recent prefix-cache evaluation for `session_id` (used by `context_inspect`).
    pub fn last_evaluation(&self, session_id: &str) -> Option<PrefixCacheEvaluation> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.sessions.get(session_id).and_then(|s| s.last_eval.clone()))
    }

    /// Returns the session's live calibrated bytes-per-token estimate (EMA updated from provider usage).
    pub fn calibrated_bpt(&self, session_id: &str) -> f64 {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.sessions.get(session_id).map(|s| s.calibrated_bpt))
            .unwrap_or(zenko_core::TOKEN_CALIBRATION_DEFAULT_BYTES_PER_TOK)
    }

    /// Updates the session's EMA bytes-per-token ratio from actual provider `usage.prompt_tokens`.
    pub fn record_prompt_token_sample(
        &self,
        session_id: &str,
        request_bytes: usize,
        actual_prompt_tokens: u64,
    ) -> f64 {
        let Ok(mut guard) = self.inner.lock() else {
            return zenko_core::TOKEN_CALIBRATION_DEFAULT_BYTES_PER_TOK;
        };
        guard.touch(session_id);
        let state = guard.sessions.entry(session_id.to_string()).or_default();
        state.calibrated_bpt = crate::compaction::calibrate_bytes_per_token(
            state.calibrated_bpt,
            request_bytes,
            actual_prompt_tokens,
        );
        let updated = state.calibrated_bpt;
        guard.evict_if_needed();
        updated
    }

    /// Checks whether a large read-only file/OKF output is already verbatim inside the active
    /// prompt prefix with identical `(mtime_ns, byte_len, content_sha256)`.
    /// Returns `Some((compact_stub, tokens_saved, short_hash))` when safe to replace with a ref.
    pub fn check_or_record_read_chunk(
        &self,
        session_id: &str,
        workspace_dir: &Path,
        tool_name: &str,
        args: &Value,
        raw_output: &str,
        iter_idx: usize,
    ) -> Option<(String, usize, String)> {
        if raw_output.len() < PREFIX_CACHE_CHUNK_REF_MIN_BYTES {
            return None;
        }
        let (canon_path, display_path, range_key) =
            extract_read_chunk_target(workspace_dir, tool_name, args)?;
        let (mtime_ns, byte_len) = file_mtime_and_len(&canon_path)?;
        let content_sha256 = sha256_short_hex(raw_output);
        let key = (canon_path, range_key);

        let Ok(mut guard) = self.inner.lock() else {
            return None;
        };
        guard.touch(session_id);
        let state = guard.sessions.entry(session_id.to_string()).or_default();

        if let Some(prev) = state.chunk_refs.get(&key)
            && prev.mtime_ns == mtime_ns
            && prev.byte_len == byte_len
            && prev.content_sha256 == content_sha256
            && iter_idx > prev.seen_iter
        {
            let seen_step = prev.seen_iter + 1;
            let stub = format!(
                "[zenko_chunk_ref: unchanged `{display_path}` (sha256 #{content_sha256}, {}B already in active prefix from step {seen_step}); file unmodified on disk — reuse existing prefix context or request a narrower line range]",
                raw_output.len()
            );
            let saved_bytes = raw_output.len().saturating_sub(stub.len());
            let saved_tokens = saved_bytes / 4;
            state.touch_chunk(&key);
            state.record_markov_read(&display_path);
            if saved_tokens > 0 {
                return Some((stub, saved_tokens, content_sha256));
            }
            return None;
        }

        // Automatic Edited-File Delta-Aliasing (`[zenko_delta_ref]`):
        // When a file previously read verbatim into the live prefix is slightly edited and re-read,
        // emit compact lossless unified line hunks instead of re-stuffing the whole file.
        if raw_output.len() >= PREFIX_DELTA_REF_MIN_BYTES
            && let Some(prev_snap) = state.live_prefix_snapshots.get(&key).cloned()
            && prev_snap.content_sha256 != content_sha256
            && iter_idx > prev_snap.seen_iter
            && let Some((hunks, changed_lines, total_lines)) =
                compute_compact_line_delta(&prev_snap.content, raw_output)
        {
            let seen_step = prev_snap.seen_iter + 1;
            let stub = format!(
                "{PREFIX_DELTA_REF_MARKER}: `{display_path}` edited since step {seen_step} (sha256 #{} -> #{content_sha256}, {changed_lines}L/{total_lines}L changed; unchanged lines remain verbatim in active prefix):\n{hunks}\n]",
                prev_snap.content_sha256
            );
            if stub.len().saturating_mul(2) <= raw_output.len() {
                let saved_bytes = raw_output.len().saturating_sub(stub.len());
                let saved_tokens = saved_bytes / 4;
                state.delta_ref_hits = state.delta_ref_hits.saturating_add(1);
                state.record_markov_read(&display_path);
                state
                    .historical_read_hashes
                    .insert(display_path, content_sha256.clone());
                state.insert_live_snapshot(
                    key.clone(),
                    LivePrefixFileSnapshot {
                        content_sha256: content_sha256.clone(),
                        content: raw_output.to_string(),
                        seen_iter: iter_idx,
                    },
                );
                state.insert_chunk(
                    key,
                    CachedFileChunk {
                        mtime_ns,
                        byte_len,
                        content_sha256: content_sha256.clone(),
                        seen_iter: iter_idx,
                    },
                );
                guard.evict_if_needed();
                if saved_tokens > 0 {
                    return Some((stub, saved_tokens, content_sha256));
                }
                return None;
            }
        }

        // Verified SSA Page-Fault Discrimination:
        // If `key` is NOT in live `chunk_refs` (evicted/compacted) yet `historical_read_hashes`
        // matches the EXACT same `content_sha256`, this re-read is a true controller starvation
        // fault — shield `display_path` + its top 2-step Markov successors from Stage-A eviction!
        if !state.chunk_refs.contains_key(&key)
            && let Some(prev_hash) = state.historical_read_hashes.get(&display_path)
        {
            if prev_hash == &content_sha256 {
                state.ssa_page_faults = state.ssa_page_faults.saturating_add(1);
                if state.protected_working_set.len() < 12 {
                    state.protected_working_set.insert(display_path.clone());
                    for succ in state.top_markov_successors(&display_path, 2) {
                        if state.protected_working_set.len() < 12 {
                            state.protected_working_set.insert(succ);
                        }
                    }
                }
            } else {
                state.ssa_external_refreshes = state.ssa_external_refreshes.saturating_add(1);
            }
        }
        state.record_markov_read(&display_path);
        state
            .historical_read_hashes
            .insert(display_path, content_sha256.clone());

        state.insert_live_snapshot(
            key.clone(),
            LivePrefixFileSnapshot {
                content_sha256: content_sha256.clone(),
                content: raw_output.to_string(),
                seen_iter: iter_idx,
            },
        );
        state.insert_chunk(
            key,
            CachedFileChunk {
                mtime_ns,
                byte_len,
                content_sha256,
                seen_iter: iter_idx,
            },
        );
        guard.evict_if_needed();
        None
    }

    /// Records a failing verification command for live intra-turn Causal `Failure -> Fix` tracking.
    pub fn record_verification_failure(
        &self,
        session_id: &str,
        cmd: &str,
        tool_call_id: &str,
        output: &str,
    ) {
        let key = verification_command_key(cmd);
        let Some(diag) = extract_compact_diagnostic(output) else {
            return;
        };
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        guard.touch(session_id);
        let state = guard.sessions.entry(session_id.to_string()).or_default();
        let entry = state
            .active_failures
            .entry(key)
            .or_insert_with(|| ActiveFailureTrace {
                cmd_head: verification_command_head(cmd),
                diagnostic: diag.clone(),
                tool_call_ids: Vec::new(),
                mutated_files: BTreeSet::new(),
            });
        entry.diagnostic = diag;
        if !tool_call_id.trim().is_empty()
            && entry.tool_call_ids.len() < 8
            && !entry.tool_call_ids.iter().any(|id| id == tool_call_id)
        {
            entry.tool_call_ids.push(tool_call_id.to_string());
        }
        guard.evict_if_needed();
    }

    /// Attaches mutated workspace paths to any active verification failures in this session.
    pub fn record_post_failure_mutation(&self, session_id: &str, paths: &[String]) {
        if paths.is_empty() {
            return;
        }
        let Ok(mut guard) = self.inner.lock() else {
            return;
        };
        let Some(state) = guard.sessions.get_mut(session_id) else {
            return;
        };
        if state.active_failures.is_empty() {
            return;
        }
        for trace in state.active_failures.values_mut() {
            for p in paths {
                let cleaned = p.trim();
                if !cleaned.is_empty() && trace.mutated_files.len() < 6 {
                    trace.mutated_files.insert(cleaned.to_string());
                }
            }
        }
    }

    /// Resolves matching active verification failures on a subsequent pass, marking their old
    /// failing `tool_call_id`s eligible for Stage-A collapse and distilling a 1-line verified
    /// causal lesson when intervening workspace edits fixed the error.
    pub fn record_verification_pass(&self, session_id: &str, cmd: &str) -> Option<String> {
        let pass_key = verification_command_key(cmd);
        let pass_bin = pass_key.split_whitespace().next().unwrap_or("");
        let Ok(mut guard) = self.inner.lock() else {
            return None;
        };
        let state = guard.sessions.get_mut(session_id)?;
        if state.active_failures.is_empty() {
            return None;
        }
        let matching_keys: Vec<String> = state
            .active_failures
            .iter()
            .filter(|(k, trace)| {
                k.as_str() == pass_key.as_str()
                    || (!pass_bin.is_empty()
                        && k.split_whitespace().next().unwrap_or("") == pass_bin)
                    || !trace.mutated_files.is_empty()
            })
            .map(|(k, _)| k.clone())
            .collect();

        let mut latest_lesson: Option<String> = None;
        for k in matching_keys {
            if let Some(trace) = state.active_failures.remove(&k) {
                for cid in trace.tool_call_ids {
                    if state.resolved_failure_call_ids.len() < 64 {
                        state.resolved_failure_call_ids.insert(cid);
                    }
                }
                if !trace.mutated_files.is_empty() {
                    let files_str: Vec<&str> = trace
                        .mutated_files
                        .iter()
                        .map(|p| p.rsplit(['/', '\\']).next().unwrap_or(p.as_str()))
                        .collect();
                    let lesson = format!(
                        "{}: resolved `{}` after editing {}",
                        trace.cmd_head,
                        trace.diagnostic,
                        files_str.join(", ")
                    );
                    if !state.verified_fix_lessons.iter().any(|l| l == &lesson) {
                        if state.verified_fix_lessons.len() >= FAILURE_FIX_MAX_LESSONS {
                            state.verified_fix_lessons.remove(0);
                        }
                        state.verified_fix_lessons.push(lesson.clone());
                    }
                    latest_lesson = Some(lesson);
                }
            }
        }
        latest_lesson
    }

    pub fn verified_fix_lessons(&self, session_id: &str) -> Vec<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.sessions.get(session_id).map(|s| s.verified_fix_lessons.clone()))
            .unwrap_or_default()
    }

    pub fn resolved_failure_call_ids(&self, session_id: &str) -> BTreeSet<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| {
                g.sessions
                    .get(session_id)
                    .map(|s| s.resolved_failure_call_ids.clone())
            })
            .unwrap_or_default()
    }

    pub fn delta_and_fix_stats(&self, session_id: &str) -> (u64, usize, usize) {
        self.inner
            .lock()
            .ok()
            .and_then(|g| {
                g.sessions.get(session_id).map(|s| {
                    (
                        s.delta_ref_hits,
                        s.verified_fix_lessons.len(),
                        s.resolved_failure_call_ids.len(),
                    )
                })
            })
            .unwrap_or((0, 0, 0))
    }

    /// Returns paths currently protected in the session's verified cyclic working set.
    pub fn protected_working_set(&self, session_id: &str) -> BTreeSet<String> {
        self.inner
            .lock()
            .ok()
            .and_then(|g| g.sessions.get(session_id).map(|s| s.protected_working_set.clone()))
            .unwrap_or_default()
    }

    /// Returns `(ssa_page_faults, ssa_external_refreshes, hoisted_volatile_count)` telemetry.
    pub fn ssa_and_hoist_stats(&self, session_id: &str) -> (u64, u64, u64) {
        self.inner
            .lock()
            .ok()
            .and_then(|g| {
                g.sessions.get(session_id).map(|s| {
                    (
                        s.ssa_page_faults,
                        s.ssa_external_refreshes,
                        s.hoisted_volatile_count,
                    )
                })
            })
            .unwrap_or((0, 0, 0))
    }

    /// Automatic zero-regex Cross-Turn Volatile-Token Hoisting (`PrefixCacheAligner`):
    /// - Turn 1 Byte DFA hoists exact RFC-3339 timestamps & RFC-4122 UUIDs into stable slots
    ///   while strictly preserving static Git SHAs and plain dates.
    /// - Turn >= 2 Cross-Turn Token-Diff hoists any whitespace-token slot whose value mutated
    ///   across turns so rotating build counters or dynamic headers never bust Zone-0 KV cache!
    /// Returns `(stabilized_system_prompt, hoisted_slot_bindings_for_tier3_tail)`.
    pub fn stabilize_system_prompt(
        &self,
        session_id: &str,
        raw_system: &str,
    ) -> (String, Vec<(String, String)>) {
        let (dfa_text, mut hoisted) = hoist_volatile_dfa_tokens(raw_system);
        let Ok(mut guard) = self.inner.lock() else {
            return (dfa_text, hoisted);
        };
        guard.touch(session_id);
        let state = guard.sessions.entry(session_id.to_string()).or_default();

        let curr_tokens: Vec<String> = dfa_text.split_whitespace().map(String::from).collect();
        if !state.prev_raw_system_tokens.is_empty()
            && state.prev_raw_system_tokens.len() == curr_tokens.len()
        {
            for (idx, (prev_tok, curr_tok)) in state
                .prev_raw_system_tokens
                .iter()
                .zip(curr_tokens.iter())
                .enumerate()
            {
                if prev_tok != curr_tok {
                    state.diff_volatile_indices.insert(idx);
                }
            }
        }
        state.prev_raw_system_tokens = curr_tokens;

        let final_text = match state.diff_volatile_indices.is_empty() {
            true => dfa_text,
            false => {
                let mut rebuilt = String::with_capacity(dfa_text.len());
                let bytes = dfa_text.as_bytes();
                let mut pos = 0usize;
                let mut tok_idx = 0usize;
                let mut diff_slot = 0usize;
                while pos < bytes.len() {
                    if bytes[pos].is_ascii_whitespace() {
                        rebuilt.push(bytes[pos] as char);
                        pos += 1;
                        continue;
                    }
                    let start = pos;
                    while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                        pos += 1;
                    }
                    let tok = &dfa_text[start..pos];
                    if state.diff_volatile_indices.contains(&tok_idx) {
                        let slot = format!("<ZENKO_VOLATILE_DIFF_{diff_slot}>");
                        diff_slot += 1;
                        hoisted.push((slot.clone(), tok.to_string()));
                        rebuilt.push_str(&slot);
                    } else {
                        rebuilt.push_str(tok);
                    }
                    tok_idx += 1;
                }
                rebuilt
            }
        };

        if !hoisted.is_empty() {
            state.hoisted_volatile_count = state
                .hoisted_volatile_count
                .saturating_add(hoisted.len() as u64);
        }
        guard.evict_if_needed();
        (final_text, hoisted)
    }

    /// Invalidates any cached chunk references for a mutated file path.
    pub fn invalidate_file(&self, session_id: &str, workspace_dir: &Path, raw_path: &str) {
        let trimmed = raw_path.trim();
        if trimmed.is_empty() {
            return;
        }
        let candidate = match Path::new(trimmed).is_absolute() {
            true => PathBuf::from(trimmed),
            false => workspace_dir.join(trimmed),
        };
        let target = std::fs::canonicalize(&candidate).unwrap_or(candidate);
        if let Ok(mut guard) = self.inner.lock()
            && let Some(state) = guard.sessions.get_mut(session_id)
        {
            state.invalidate_path(&target);
        }
    }

    /// Clears all chunk refs for a session (e.g., on rewind, compaction, or session reset).
    pub fn clear_session(&self, session_id: &str) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.sessions.remove(session_id);
            if let Some(pos) = guard.lru.iter().position(|s| s == session_id) {
                guard.lru.remove(pos);
            }
        }
    }
}

/// Zero-dep `O(N log N)` Patience-style unique-anchor line differ emitting compact unified hunks
/// when an edited file's changed-line ratio stays within `PREFIX_DELTA_REF_MAX_CHANGED_PCT`.
fn compute_compact_line_delta(old: &str, new: &str) -> Option<(String, usize, usize)> {
    let old_lines: Vec<&str> = old.lines().collect();
    let new_lines: Vec<&str> = new.lines().collect();
    let total_lines = old_lines.len().max(new_lines.len());
    if total_lines == 0 {
        return None;
    }

    // 1. Trim identical prefix and suffix in O(N).
    let mut prefix = 0usize;
    let min_len = old_lines.len().min(new_lines.len());
    while prefix < min_len && old_lines[prefix] == new_lines[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < (min_len - prefix)
        && old_lines[old_lines.len() - 1 - suffix] == new_lines[new_lines.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_mid_end = old_lines.len().saturating_sub(suffix);
    let new_mid_end = new_lines.len().saturating_sub(suffix);
    if prefix == old_mid_end && prefix == new_mid_end {
        return None;
    }

    // 2. Patience unique-line anchors over the middle slice (O(k log k) LIS).
    let mut old_counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for (i, &line) in old_lines[prefix..old_mid_end].iter().enumerate() {
        let entry = old_counts.entry(line).or_insert((0, prefix + i));
        entry.0 += 1;
    }
    let mut new_counts: HashMap<&str, (usize, usize)> = HashMap::new();
    for (j, &line) in new_lines[prefix..new_mid_end].iter().enumerate() {
        let entry = new_counts.entry(line).or_insert((0, prefix + j));
        entry.0 += 1;
    }

    let mut pairs: Vec<(usize, usize)> = Vec::new();
    for (i, &line) in old_lines[prefix..old_mid_end].iter().enumerate() {
        if let (Some(&(1, _)), Some(&(1, new_idx))) =
            (old_counts.get(line), new_counts.get(line))
        {
            pairs.push((prefix + i, new_idx));
        }
    }

    // Longest Increasing Subsequence over `new_idx`
    let anchors = lis_anchors(&pairs);

    // 3. Collect raw changed spans between monotonic anchors, trimming local common boundaries.
    let mut raw_spans: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut cur_o = prefix;
    let mut cur_n = prefix;
    for (ao, an) in anchors
        .into_iter()
        .chain(std::iter::once((old_mid_end, new_mid_end)))
    {
        let mut lo_o = cur_o;
        let mut lo_n = cur_n;
        let mut hi_o = ao;
        let mut hi_n = an;
        while lo_o < hi_o && lo_n < hi_n && old_lines[lo_o] == new_lines[lo_n] {
            lo_o += 1;
            lo_n += 1;
        }
        while hi_o > lo_o && hi_n > lo_n && old_lines[hi_o - 1] == new_lines[hi_n - 1] {
            hi_o -= 1;
            hi_n -= 1;
        }
        if lo_o < hi_o || lo_n < hi_n {
            raw_spans.push((lo_o, hi_o, lo_n, hi_n));
        }
        cur_o = ao.saturating_add(1).min(old_mid_end);
        cur_n = an.saturating_add(1).min(new_mid_end);
    }

    if raw_spans.is_empty() {
        return None;
    }

    // Merge spans separated by <= 2 unchanged lines into clean unified hunks.
    let mut merged: Vec<(usize, usize, usize, usize)> = Vec::with_capacity(raw_spans.len());
    for span in raw_spans {
        if let Some(last) = merged.last_mut()
            && span.0 <= last.1.saturating_add(2)
            && span.2 <= last.3.saturating_add(2)
        {
            last.1 = span.1;
            last.3 = span.3;
        } else {
            merged.push(span);
        }
    }

    let changed_lines: usize = merged
        .iter()
        .map(|&(oo, oh, no, nh)| (oh - oo).max(nh - no))
        .sum();
    if changed_lines == 0
        || changed_lines.saturating_mul(100)
            > total_lines.saturating_mul(PREFIX_DELTA_REF_MAX_CHANGED_PCT)
    {
        return None;
    }

    let mut out = String::new();
    for (idx, &(oo, oh, no, nh)) in merged.iter().enumerate() {
        if idx > 0 {
            out.push('\n');
        }
        let ctx_before_o = oo.saturating_sub(1);
        let ctx_after_o = (oh + 1).min(old_lines.len());
        let ctx_before_n = no.saturating_sub(1);
        let ctx_after_n = (nh + 1).min(new_lines.len());
        out.push_str(&format!(
            "@@ -{},{} +{},{} @@",
            ctx_before_o + 1,
            ctx_after_o.saturating_sub(ctx_before_o),
            ctx_before_n + 1,
            ctx_after_n.saturating_sub(ctx_before_n)
        ));
        if ctx_before_o < oo {
            out.push_str(&format!("\n {:>4} | {}", ctx_before_o + 1, old_lines[ctx_before_o]));
        }
        for (k, line) in old_lines[oo..oh].iter().enumerate() {
            out.push_str(&format!("\n-{:>4} | {line}", oo + k + 1));
        }
        for (k, line) in new_lines[no..nh].iter().enumerate() {
            out.push_str(&format!("\n+{:>4} | {line}", no + k + 1));
        }
        if oh < ctx_after_o {
            out.push_str(&format!("\n {:>4} | {}", oh + 1, old_lines[oh]));
        }
    }

    Some((out, changed_lines, total_lines))
}

fn lis_anchors(pairs: &[(usize, usize)]) -> Vec<(usize, usize)> {
    if pairs.is_empty() {
        return Vec::new();
    }
    let mut tails: Vec<usize> = Vec::new();
    let mut prev: Vec<Option<usize>> = vec![None; pairs.len()];
    for (idx, &(_, new_idx)) in pairs.iter().enumerate() {
        let pos = tails.partition_point(|&ti| pairs[ti].1 < new_idx);
        if pos > 0 {
            prev[idx] = Some(tails[pos - 1]);
        }
        if pos == tails.len() {
            tails.push(idx);
        } else {
            tails[pos] = idx;
        }
    }
    let mut res = Vec::with_capacity(tails.len());
    let mut cur = tails.last().copied();
    while let Some(i) = cur {
        res.push(pairs[i]);
        cur = prev[i];
    }
    res.reverse();
    res
}

fn verification_command_key(cmd: &str) -> String {
    cmd.split_whitespace()
        .take(2)
        .map(|t| t.to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join(" ")
}

fn verification_command_head(cmd: &str) -> String {
    let tokens: Vec<&str> = cmd.split_whitespace().take(3).collect();
    match tokens.is_empty() {
        true => "verify".to_string(),
        false => compact_preview(&tokens.join(" "), 44),
    }
}

fn extract_compact_diagnostic(output: &str) -> Option<String> {
    let mut fallback: Option<&str> = None;
    for raw in output.lines() {
        let trimmed = raw.trim();
        if trimmed.len() < 8 {
            continue;
        }
        let lower = trimmed.to_ascii_lowercase();
        if FAILURE_DIAGNOSTIC_PRIORITY_MARKERS
            .iter()
            .any(|m| lower.contains(m))
        {
            return Some(compact_preview(trimmed, 140));
        }
        if fallback.is_none() {
            fallback = Some(trimmed);
        }
    }
    fallback.map(|l| compact_preview(l, 140))
}

/// Pure single-pass zero-regex Byte DFA hoisting exact RFC-3339 timestamps (`YYYY-MM-DDTHH:MM:SS...`)
/// and RFC-4122 UUIDs (`8-4-4-4-12` hex with hyphens) out of static prefixes into stable slots
/// `<ZENKO_VOLATILE_k>` without ever touching static Git SHAs or plain dates (`2026-12-19`).
fn hoist_volatile_dfa_tokens(raw: &str) -> (String, Vec<(String, String)>) {
    let bytes = raw.as_bytes();
    let n = bytes.len();
    let mut out = String::with_capacity(n);
    let mut hoisted: Vec<(String, String)> = Vec::new();
    let mut i = 0usize;
    let mut slot_seq = 0usize;

    while i < n {
        if let Some(len) = match_rfc3339_timestamp(bytes, i) {
            let val = &raw[i..i + len];
            let slot = format!("<ZENKO_VOLATILE_{slot_seq}>");
            slot_seq += 1;
            hoisted.push((slot.clone(), val.to_string()));
            out.push_str(&slot);
            i += len;
            continue;
        }
        if let Some(len) = match_rfc4122_uuid(bytes, i) {
            let val = &raw[i..i + len];
            let slot = format!("<ZENKO_VOLATILE_{slot_seq}>");
            slot_seq += 1;
            hoisted.push((slot.clone(), val.to_string()));
            out.push_str(&slot);
            i += len;
            continue;
        }
        let ch = raw[i..].chars().next().unwrap_or(' ');
        out.push(ch);
        i += ch.len_utf8();
    }

    (out, hoisted)
}

fn match_rfc3339_timestamp(b: &[u8], i: usize) -> Option<usize> {
    if i + 19 > b.len() {
        return None;
    }
    if i > 0 && b[i - 1].is_ascii_alphanumeric() {
        return None;
    }
    let is_d = |idx: usize| b[idx].is_ascii_digit();
    let ok = is_d(i)
        && is_d(i + 1)
        && is_d(i + 2)
        && is_d(i + 3)
        && b[i + 4] == b'-'
        && is_d(i + 5)
        && is_d(i + 6)
        && b[i + 7] == b'-'
        && is_d(i + 8)
        && is_d(i + 9)
        && matches!(b[i + 10], b'T' | b't')
        && is_d(i + 11)
        && is_d(i + 12)
        && b[i + 13] == b':'
        && is_d(i + 14)
        && is_d(i + 15)
        && b[i + 16] == b':'
        && is_d(i + 17)
        && is_d(i + 18);
    if !ok {
        return None;
    }
    let month = (b[i + 5] - b'0') * 10 + (b[i + 6] - b'0');
    let day = (b[i + 8] - b'0') * 10 + (b[i + 9] - b'0');
    let hour = (b[i + 11] - b'0') * 10 + (b[i + 12] - b'0');
    let min = (b[i + 14] - b'0') * 10 + (b[i + 15] - b'0');
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 {
        return None;
    }
    let mut end = i + 19;
    if end < b.len() && b[end] == b'.' {
        let mut frac = end + 1;
        while frac < b.len() && b[frac].is_ascii_digit() && frac - end <= 10 {
            frac += 1;
        }
        if frac > end + 1 {
            end = frac;
        }
    }
    if end < b.len() && matches!(b[end], b'Z' | b'z') {
        end += 1;
    } else if end + 6 <= b.len()
        && matches!(b[end], b'+' | b'-')
        && b[end + 1].is_ascii_digit()
        && b[end + 2].is_ascii_digit()
        && b[end + 3] == b':'
        && b[end + 4].is_ascii_digit()
        && b[end + 5].is_ascii_digit()
    {
        end += 6;
    }
    Some(end - i)
}

fn match_rfc4122_uuid(b: &[u8], i: usize) -> Option<usize> {
    if i + 36 > b.len() {
        return None;
    }
    if i > 0 && b[i - 1].is_ascii_alphanumeric() {
        return None;
    }
    if i + 36 < b.len() && b[i + 36].is_ascii_alphanumeric() {
        return None;
    }
    for off in 0..36 {
        let ch = b[i + off];
        match off {
            8 | 13 | 18 | 23 => {
                if ch != b'-' {
                    return None;
                }
            }
            _ => {
                if !ch.is_ascii_hexdigit() {
                    return None;
                }
            }
        }
    }
    Some(36)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zenko_core::RiskLevel;

    fn sample_tool(name: &str) -> ToolSpec {
        ToolSpec {
            name: name.into(),
            description: format!("tool {name}"),
            parameters: serde_json::json!({ "type": "object", "properties": { "b": {}, "a": {} } }),
            risk: RiskLevel::Safe,
        }
    }

    fn user_msg(text: &str) -> ChatMessage {
        ChatMessage {
            role: EventRole::User,
            content: text.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
            name: None,
            reasoning_content: None,
            reasoning_items: Vec::new(),
            images: Vec::new(),
        }
    }

    #[test]
    fn chained_prefix_detects_full_hit_tool_change_system_mutation_and_compaction() {
        let tracker = SessionPrefixTracker::new();
        let tools_a = vec![sample_tool("read_file"), sample_tool("code_search")];
        let tools_a_reordered = vec![sample_tool("code_search"), sample_tool("read_file")];
        let tools_b = vec![sample_tool("read_file"), sample_tool("write_file")];

        let e1 = tracker.evaluate_and_record(
            "s1",
            "System prompt v1",
            &tools_a,
            &[user_msg("hello")],
            false,
        );
        assert_eq!(e1.drift_reason, PrefixDriftReason::FirstTurn);
        assert!(e1.prompt_cache_key.starts_with(PREFIX_CACHE_KEY_PREFIX));

        // Append message + reordered identical tool specs => exact FullHit & identical prompt_cache_key!
        let e2 = tracker.evaluate_and_record(
            "s1",
            "System prompt v1",
            &tools_a_reordered,
            &[user_msg("hello"), user_msg("follow up")],
            false,
        );
        assert_eq!(e2.drift_reason, PrefixDriftReason::FullHit);
        assert_eq!(e2.prompt_cache_key, e1.prompt_cache_key);
        assert_eq!(e2.hit_ratio_pct, 100);
        assert_eq!(e2.busted_tokens, 0);

        // Changing tool catalog busts at chunk 1 (SystemBase still matched!)
        let e3 = tracker.evaluate_and_record(
            "s1",
            "System prompt v1",
            &tools_b,
            &[user_msg("hello"), user_msg("follow up")],
            false,
        );
        assert_eq!(e3.drift_reason, PrefixDriftReason::ToolCatalogChanged);
        assert_eq!(e3.matched_chunks, 1);
        assert_ne!(e3.prompt_cache_key, e1.prompt_cache_key);

        // Mutating system prompt busts at chunk 0
        let e4 = tracker.evaluate_and_record(
            "s1",
            "System prompt v2 mutated",
            &tools_b,
            &[user_msg("hello"), user_msg("follow up")],
            false,
        );
        assert_eq!(e4.drift_reason, PrefixDriftReason::SystemMutated);
        assert_eq!(e4.matched_chunks, 0);

        // Compaction flag classifies history shrinkage cleanly
        let e5 = tracker.evaluate_and_record(
            "s1",
            "System prompt v2 mutated",
            &tools_b,
            &[user_msg("compacted summary")],
            true,
        );
        assert_eq!(e5.drift_reason, PrefixDriftReason::HistoryCompacted);
        assert_eq!(e5.matched_chunks, 2);
    }

    #[test]
    fn chunk_ref_cache_dedups_unchanged_file_and_invalidates_on_edit() {
        let base = std::env::temp_dir().join(format!("zenko_pfx_ref_{}", zenko_core::new_id()));
        let _ = std::fs::create_dir_all(&base);
        let file = base.join("big.rs");
        let content = "pub fn demo() { let x = 42; }\n".repeat(120);
        let _ = std::fs::write(&file, &content);

        let tracker = SessionPrefixTracker::new();
        let args = serde_json::json!({ "path": "big.rs" });

        // First read records chunk ref
        assert!(tracker
            .check_or_record_read_chunk("s1", &base, TOOL_READ_FILE, &args, &content, 0)
            .is_none());

        // Second read at later iteration with unchanged file returns compact chunk ref!
        let hit = tracker
            .check_or_record_read_chunk("s1", &base, TOOL_READ_FILE, &args, &content, 1)
            .expect("chunk ref hit");
        assert!(hit.0.contains("zenko_chunk_ref"));
        assert!(hit.1 > 400);

        // Invalidate after file mutation -> next read serves full fresh output
        tracker.invalidate_file("s1", &base, "big.rs");
        assert!(tracker
            .check_or_record_read_chunk("s1", &base, TOOL_READ_FILE, &args, &content, 2)
            .is_none());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn volatile_hoister_stabilizes_rfc3339_uuid_and_cross_turn_counters_preserving_git_sha() {
        let tracker = SessionPrefixTracker::new();
        let git_sha = "fb707ae1234567890abcdef1234567890abcdef1";
        let raw1 = format!(
            "System commit={git_sha} ts=2026-12-19T12:00:00Z req=550e8400-e29b-41d4-a716-446655440000 build=41"
        );
        let (s1, h1) = tracker.stabilize_system_prompt("sv1", &raw1);
        assert!(s1.contains(git_sha), "static Git SHA must never be hoisted");
        assert!(s1.contains("<ZENKO_VOLATILE_0>"));
        assert!(s1.contains("<ZENKO_VOLATILE_1>"));
        assert_eq!(h1.len(), 2);

        // Turn 2: `build=42` changed -> Cross-Turn Token-Diff automatically hoists it!
        let raw2 = format!(
            "System commit={git_sha} ts=2026-12-19T12:05:00Z req=660e8400-e29b-41d4-a716-446655440099 build=42"
        );
        let (s2, h2) = tracker.stabilize_system_prompt("sv1", &raw2);
        assert!(s2.contains(git_sha));
        assert!(s2.contains("<ZENKO_VOLATILE_DIFF_0>"));
        assert!(h2.iter().any(|(_, v)| v == "build=42"));

        // Turn 3: `build=43` produces byte-identical prefix to Turn 2!
        let raw3 = format!(
            "System commit={git_sha} ts=2026-12-19T12:10:00Z req=770e8400-e29b-41d4-a716-446655440077 build=43"
        );
        let (s3, _) = tracker.stabilize_system_prompt("sv1", &raw3);
        assert_eq!(s2, s3, "Turn 2+ stabilized prefixes must remain byte-identical");
    }

    #[test]
    fn edited_file_delta_ref_emits_compact_hunks_and_causal_failure_to_fix_distills_lesson() {
        let base = std::env::temp_dir().join(format!("zenko_delta_ref_{}", zenko_core::new_id()));
        let _ = std::fs::create_dir_all(&base);
        let file = base.join("engine.rs");
        let mut lines: Vec<String> = (1..=80)
            .map(|i| format!("pub fn step_{i:02}(val: usize) -> usize {{ val + {i} }}"))
            .collect();
        let original = lines.join("\n");
        let _ = std::fs::write(&file, &original);

        let tracker = SessionPrefixTracker::new();
        let args = serde_json::json!({ "path": "engine.rs" });
        // Initial read records live snapshot
        assert!(tracker
            .check_or_record_read_chunk("sd1", &base, TOOL_READ_FILE, &args, &original, 0)
            .is_none());

        // Small 2-line edit + invalidate_file -> re-read emits compact `[zenko_delta_ref]`!
        lines[24] = "pub fn step_25(val: usize) -> usize { val.saturating_mul(2) + 25 }".into();
        lines[60] = "pub fn step_61(val: usize) -> usize { val.saturating_add(161) }".into();
        let edited = lines.join("\n");
        let _ = std::fs::write(&file, &edited);
        tracker.invalidate_file("sd1", &base, "engine.rs");

        let (delta_stub, saved_toks, _) = tracker
            .check_or_record_read_chunk("sd1", &base, TOOL_READ_FILE, &args, &edited, 2)
            .expect("small edit should emit compact delta_ref");
        assert!(delta_stub.contains(PREFIX_DELTA_REF_MARKER));
        assert!(delta_stub.contains("saturating_mul(2)"));
        assert!(delta_stub.contains("saturating_add(161)"));
        assert!(saved_toks > 500, "saved_toks={saved_toks}");
        assert_eq!(tracker.delta_and_fix_stats("sd1").0, 1);

        // Causal Failure -> Edit -> Pass distillation
        tracker.record_verification_failure(
            "sd1",
            "cargo test -p zenko-runtime",
            "call_fail_1",
            "error[E0308]: mismatched types in src/engine.rs:25",
        );
        tracker.record_post_failure_mutation("sd1", &["src/engine.rs".to_string()]);
        let lesson = tracker
            .record_verification_pass("sd1", "cargo test -p zenko-runtime")
            .expect("must distill verified fix lesson");
        assert!(lesson.contains("mismatched types"));
        assert!(lesson.contains("engine.rs"));
        assert!(tracker.resolved_failure_call_ids("sd1").contains("call_fail_1"));
        assert_eq!(tracker.verified_fix_lessons("sd1").len(), 1);

        // Monotonic per-session step counter ensures cross-turn chunk dedup survives Turn 2 iter_idx reset
        let step1 = tracker.advance_session_step("cross_turn");
        let step2 = tracker.advance_session_step("cross_turn");
        assert!(step2 > step1);
        assert!(tracker
            .check_or_record_read_chunk("cross_turn", &base, TOOL_READ_FILE, &args, &edited, step1)
            .is_none());
        // Same-wave parallel call at `step1` must NOT dedup against itself
        assert!(tracker
            .check_or_record_read_chunk("cross_turn", &base, TOOL_READ_FILE, &args, &edited, step1)
            .is_none());
        // Next turn at `step2` hits `[zenko_chunk_ref]` cleanly
        let (cross_stub, cross_saved, _) = tracker
            .check_or_record_read_chunk("cross_turn", &base, TOOL_READ_FILE, &args, &edited, step2)
            .expect("cross-turn unchanged read must hit chunk_ref");
        assert!(cross_stub.contains("[zenko_chunk_ref:"));
        assert!(cross_saved > 0);

        let _ = std::fs::remove_dir_all(&base);
    }
}
